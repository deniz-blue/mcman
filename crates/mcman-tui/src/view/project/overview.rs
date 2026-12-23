use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, OverviewRow, ProjectView, Section},
    markdown::Block,
    pictures::PictureKey,
    view::{
        menu::{MenuColumns, MenuRow},
        project::{
            about::{self, Item},
            header, picture, runs_on,
        },
    },
};

const GAP: u16 = 2;

fn rows_of(text: &Paragraph, width: u16) -> u16 {
    u16::try_from(text.line_count(width.max(1))).unwrap_or(u16::MAX)
}

#[derive(Clone, Copy)]
struct Scrolled {
    area: Rect,
    scroll: u16,
}

impl Scrolled {
    fn part(&self, top: u16, rows: u16) -> Option<(Rect, u16)> {
        let skipped = self.scroll.saturating_sub(top);
        let y = top.saturating_sub(self.scroll);
        if skipped >= rows || y >= self.area.height {
            return None;
        }
        let place = Rect {
            y: self.area.y + y,
            height: (rows - skipped).min(self.area.height - y),
            ..self.area
        };

        Some((place, skipped))
    }

    fn paragraph(&self, frame: &mut Frame, x: u16, top: u16, text: Paragraph, width: u16) {
        if let Some((place, skipped)) = self.part(top, rows_of(&text, width)) {
            let place = Rect { x, width, ..place };
            frame.render_widget(text.scroll((skipped, 0)), place);
        }
    }
}

fn download_row(app: &App) -> MenuRow {
    let release = app.project().and_then(|view| app.release_to_download(view));
    let value = release.map(|release| {
        let number = Span::raw(release.dated.release.version_number.clone());
        let words = Span::styled(format!("  {}", runs_on(release)), app.colors.dim);

        Line::from(vec![number, words])
    });

    MenuRow {
        label: Line::styled("Download", app.colors.good),
        value,
        opens: false,
    }
}

fn menu_row(app: &App, row: OverviewRow) -> MenuRow {
    match row {
        OverviewRow::Download => download_row(app),
        OverviewRow::Add => MenuRow {
            label: Line::styled("Add", app.colors.good),
            value: None,
            opens: false,
        },
        OverviewRow::Open(section, count) => {
            let name = match section {
                Section::Overview => "",
                Section::Versions => "Versions",
                Section::Gallery => "Gallery",
                Section::Links => "Links",
            };

            MenuRow {
                label: Line::raw(name),
                value: Some(Line::styled(count.to_string(), app.colors.dim)),
                opens: true,
            }
        }
    }
}

struct Header {
    icon: Option<PictureKey>,
    words: Paragraph<'static>,
    words_width: u16,
    indent: u16,
    rows: u16,
}

impl Header {
    fn of(app: &App, view: &ProjectView, width: u16) -> Self {
        let icon = header::icon(app, view);
        let words = header::words(app, view);
        let indent = icon.as_ref().map_or(0, |key| key.columns + GAP);
        let words_width = width.saturating_sub(indent).max(1);
        let word_rows = rows_of(&words, words_width);
        let rows = match icon {
            Some(_) => word_rows.max(header::ICON_ROWS),
            None => word_rows,
        };

        Self {
            icon,
            words,
            words_width,
            indent,
            rows,
        }
    }

    fn draw(self, frame: &mut Frame, page: &Scrolled, app: &mut App, full: Rect) {
        if let Some(key) = self.icon {
            app.pictures.want(&key);
            if let Some((place, skipped)) = page.part(0, header::ICON_ROWS) {
                let place = Rect {
                    width: key.columns.min(full.width),
                    ..place
                };
                picture::draw(frame, place, skipped, app, &key, "");
            }
        }
        page.paragraph(frame, full.x + self.indent, 0, self.words, self.words_width);
    }
}

struct Text<'a> {
    status: Paragraph<'static>,
    status_rows: u16,
    body: Vec<Item<'a>>,
    body_rows: u16,
    facts: Paragraph<'static>,
    facts_rows: u16,
}

fn status_of(app: &App, view: &ProjectView) -> Option<Line<'static>> {
    match &view.page {
        Some(Err(problem)) => Some(Line::styled(problem.clone(), app.colors.bad)),
        Some(Ok(_)) if view.is_body_shown => None,
        _ => Some(Line::styled("⏳", app.colors.dim)),
    }
}

impl<'a> Text<'a> {
    fn of(app: &mut App, width: u16, blocks: Option<&'a [Block]>) -> Option<Self> {
        let view = app.project()?;
        let status = status_of(app, view);
        let facts = view.loaded().filter(|_| status.is_none()).map(about::facts);
        let is_shown = facts.is_some();
        let status = Paragraph::new(status.into_iter().collect::<Vec<_>>());
        let status = status.wrap(Wrap { trim: true });
        let facts = Paragraph::new(facts.unwrap_or_default())
            .style(app.colors.dim)
            .wrap(Wrap { trim: true });
        let (body, body_rows) = match blocks.filter(|_| is_shown) {
            Some(blocks) => about::flow(app, blocks, width),
            None => (Vec::new(), 0),
        };

        Some(Self {
            status_rows: rows_of(&status, width),
            status,
            body,
            body_rows,
            facts_rows: rows_of(&facts, width),
            facts,
        })
    }

    fn facts_at(&self) -> u16 {
        self.status_rows + self.body_rows + u16::from(self.body_rows > 0)
    }

    fn rows(&self) -> u16 {
        self.facts_at().saturating_add(self.facts_rows)
    }

    fn draw(self, frame: &mut Frame, page: &Scrolled, app: &mut App, top: u16) {
        let Scrolled { area, scroll } = *page;
        let facts_at = top + self.facts_at();
        page.paragraph(frame, area.x, top, self.status, area.width);
        about::draw(frame, area, app, self.body, top + self.status_rows, scroll);
        page.paragraph(frame, area.x, facts_at, self.facts, area.width);
    }
}

pub fn draw(frame: &mut Frame, full: Rect, body: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let selected = view.selected;
    let header = Header::of(app, view, full.width);
    let rows: Vec<MenuRow> = app
        .overview_rows(view)
        .into_iter()
        .map(|row| menu_row(app, row))
        .collect();
    let columns = MenuColumns::fitting(&rows, body.width);
    let heights: Vec<u16> = rows.iter().map(|row| columns.rows_taken(row)).collect();
    let rows_at = header.rows + 1;
    let row_count: u16 = heights.iter().sum();
    let text_at = rows_at + row_count + u16::from(row_count > 0);
    let blocks = about::laid_out(app, body.width);
    let Some(text) = Text::of(app, body.width, blocks.as_deref()) else {
        return;
    };
    let total = text_at.saturating_add(text.rows());
    let Some(view) = app.project_mut() else {
        return;
    };
    view.scroll = view.scroll.min(total.saturating_sub(body.height));
    let page = Scrolled {
        area: body,
        scroll: view.scroll,
    };

    header.draw(frame, &page, app, full);
    let mut at = rows_at;
    for (index, (row, height)) in rows.into_iter().zip(heights).enumerate() {
        if let Some((place, _)) = page.part(at, height) {
            columns.draw(frame, place, app, row, Some(index), index == selected);
        }
        at += height;
    }
    text.draw(frame, &page, app, text_at);
}
