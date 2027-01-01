use std::rc::Rc;

use mcman_editing::{describe::Support, project_page::ProjectPage};
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{bases_of, App, ProjectView, ROWS_KEPT_FOR_A_LATE_PICTURE},
    hits::ClickTarget,
    markdown::{self, BodyPicture, MarkdownBlock},
    pictures::{Held, PictureKey},
    view::{column::Visible, project::picture},
};

const GAP: u16 = 1;

pub struct PlacedPicture {
    x: u16,
    y: u16,
    columns: u16,
    rows: u16,
    key: PictureKey,
    picture: BodyPicture,
}

pub enum AboutPart<'a> {
    Line(u16, &'a Line<'static>),
    Picture(PlacedPicture),
}

fn words_of(app: &App, picture: &BodyPicture, key: &PictureKey) -> Option<u16> {
    let is_words =
        !app.ui.pictures.are_shown() || matches!(app.ui.pictures.get(key), Some(Held::Failed));

    is_words.then(|| picture.alt.width() as u16)
}

pub fn flow<'a>(
    app: &mut App,
    blocks: &'a [MarkdownBlock],
    width: u16,
) -> (Vec<AboutPart<'a>>, u16) {
    let mut items = Vec::new();
    let mut y = 0;
    let mut last_painted = None;

    for block in blocks {
        let pictures = match block {
            MarkdownBlock::Text(line) => {
                items.push(AboutPart::Line(y, line));
                y += 1;
                continue;
            }
            MarkdownBlock::Pictures(pictures) => pictures,
        };
        let (mut x, mut tallest) = (0, 0);

        for picture in pictures {
            let key = app.body_picture_key(&picture.url, picture.width);
            app.ui.pictures.want(&key);
            let (columns, rows) = match words_of(app, picture, &key) {
                Some(columns) => (columns.min(width), 1),
                None if last_painted == Some(picture.nth_in_body) => continue,
                None => {
                    last_painted = Some(picture.nth_in_body);
                    picture::size(app, &key, ROWS_KEPT_FOR_A_LATE_PICTURE)
                }
            };
            if x > 0 && x + columns > width {
                (x, y, tallest) = (0, y + tallest, 0);
            }
            items.push(AboutPart::Picture(PlacedPicture {
                x,
                y,
                columns,
                rows,
                key,
                picture: picture.clone(),
            }));
            x += columns + GAP;
            tallest = tallest.max(rows);
        }
        y += tallest;
    }

    (items, y)
}

pub fn laid_out(app: &mut App, width: u16) -> Option<Rc<[MarkdownBlock]>> {
    let view = app.project()?;
    if let Some((for_width, blocks)) = &view.laid_out {
        if *for_width == width {
            return Some(Rc::clone(blocks));
        }
    }
    let page = view.loaded()?;
    let blocks: Rc<[MarkdownBlock]> =
        markdown::blocks(&page.body, &bases_of(page), width, &app.ui.colors).into();
    app.project_mut()?.laid_out = Some((width, Rc::clone(&blocks)));

    Some(blocks)
}

fn draw_placed(frame: &mut Frame, area: Rect, app: &mut App, placed: &PlacedPicture, scroll: u16) {
    let skipped = scroll.saturating_sub(placed.y);
    if skipped >= placed.rows {
        return;
    }
    let top = area.y + placed.y.saturating_sub(scroll);
    let place = Rect::new(
        area.x + placed.x,
        top,
        placed.columns,
        placed.rows - skipped,
    )
    .intersection(area);
    if place.is_empty() {
        return;
    }
    if matches!(app.ui.pictures.get(&placed.key), Some(Held::Loading)) {
        app.ui.pictures.mark_shown_empty(&placed.picture.url);
    }
    picture::draw(
        frame,
        Visible { place, skipped },
        app,
        &placed.key,
        &placed.picture.alt,
    );
    if let Some(link) = &placed.picture.link {
        app.ui
            .drawn
            .hits
            .add(place, ClickTarget::Link(link.clone()));
        if !matches!(app.ui.pictures.get(&placed.key), Some(Held::Ready(_))) {
            let style = app.ui.colors.accent.add_modifier(Modifier::UNDERLINED);
            frame.buffer_mut().set_style(place, style);
        }
    }
}

fn support_word(support: Support) -> &'static str {
    match support {
        Support::Required => "required",
        Support::Optional => "optional",
        Support::Unsupported => "unsupported",
    }
}

fn facts(page: &ProjectPage) -> Vec<Line<'static>> {
    let side = |name: &str, support: Option<Support>| {
        let word = support_word(support?);

        Some(format!("{name} {word}"))
    };
    let licence = page.licence.as_ref().map(|licence| licence.name.clone());
    let terms = [
        side("client", page.client),
        side("server", page.server),
        licence,
    ];
    let terms: Vec<String> = terms.into_iter().flatten().collect();

    [page.categories.join(", "), terms.join("   ")]
        .into_iter()
        .filter(|words| !words.is_empty())
        .map(Line::from)
        .collect()
}

fn draw_items(frame: &mut Frame, area: Rect, app: &mut App, items: Vec<AboutPart>, scroll: u16) {
    for item in items {
        match item {
            AboutPart::Line(y, line) => {
                if y >= scroll && y - scroll < area.height {
                    let place = Rect::new(area.x, area.y + y - scroll, area.width, 1);
                    frame.render_widget(line, place);
                }
            }
            AboutPart::Picture(placed) => {
                if placed.y < scroll.saturating_add(area.height) {
                    draw_placed(frame, area, app, &placed, scroll);
                }
            }
        }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    if app.project().is_some_and(|view| !view.is_body_shown) {
        return frame.render_widget(Line::styled("⏳", app.ui.colors.dim), area);
    }
    let Some(blocks) = laid_out(app, area.width) else {
        return;
    };
    let (items, body_rows) = flow(app, &blocks, area.width);
    let Some(page) = app.project().and_then(ProjectView::loaded) else {
        return;
    };
    let facts = Paragraph::new(facts(page))
        .style(app.ui.colors.dim)
        .wrap(Wrap { trim: true });
    let facts_at = body_rows + u16::from(body_rows > 0);
    let facts_rows = u16::try_from(facts.line_count(area.width.max(1))).unwrap_or(u16::MAX);
    let total = facts_at.saturating_add(facts_rows);
    let Some(view) = app.project_mut() else {
        return;
    };
    view.scroll = view.scroll.min(total.saturating_sub(area.height));
    let scroll = view.scroll;
    let top = facts_at.saturating_sub(scroll).min(area.height);
    let place = Rect {
        y: area.y + top,
        height: area.height - top,
        ..area
    };
    frame.render_widget(facts.scroll((scroll.saturating_sub(facts_at), 0)), place);
    draw_items(frame, area, app, items, scroll);
}
