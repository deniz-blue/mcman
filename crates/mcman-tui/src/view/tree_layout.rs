use std::iter;

use ratatui::{
    layout::{Constraint, Rect},
    text::{Line, Span, Text},
    widgets::{Row, Table},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{pages::DrawFromTheApp, tree::TreePage, App},
    art,
    colors::Colors,
    hits::ClickTarget,
    icons::Icon,
    view::{
        column, draw_beside_a_name,
        popup::Anchor,
        text_field,
        tree::{cells, format_icon, Cells, RowArt},
    },
};

const NARROW: u16 = 60;
const GAPS: u16 = 4;
const SECOND_LINE_INDENT: usize = 6;
const UNDER_THE_NAME: usize = 6;

struct Columns {
    version: u16,
    newer: u16,
    settings: u16,
    source: u16,
    are_side_by_side: bool,
}

impl Columns {
    fn fitting(all: &[Cells], width: u16) -> Self {
        let widest = |of: fn(&Cells) -> usize| all.iter().map(of).max().unwrap_or(0) as u16;
        let version = widest(|cells| cells.version.width());
        let newer = widest(|cells| cells.newer.width());
        let settings = widest(|cells| cells.settings.width());
        let source = if width < NARROW {
            0
        } else {
            widest(|cells| cells.source.width())
        };
        let name = widest(|cells| cells.name.width());

        Self {
            version,
            newer,
            settings,
            source,
            are_side_by_side: name + version + newer + settings + source + GAPS <= width,
        }
    }

    fn drawn_row(&self, app: &App, mut cells: Cells, width: u16) -> DrawnRow {
        let (fold, typed_at, art) = (cells.fold, cells.typed_at, cells.art.take());
        if !self.are_side_by_side {
            let lines = cells.lay_out(&app.ui.colors, width);
            let height = lines.len() as u16;

            return DrawnRow {
                widget: Row::new([Text::from(lines)]).height(height),
                height,
                fold,
                typed_at,
                art,
            };
        }
        let source_style = if cells.is_copied {
            app.ui.colors.from_disk
        } else {
            app.ui.colors.dim
        };
        let tail = [
            (self.version, cells.version.right_aligned()),
            (self.newer, Line::styled(cells.newer, app.ui.colors.accent)),
            (self.settings, cells.settings),
            (
                self.source,
                Line::styled(cells.source, source_style).right_aligned(),
            ),
        ];
        let shown = tail
            .into_iter()
            .filter(|(width, _)| *width > 0)
            .map(|(_, cell)| cell);

        DrawnRow {
            widget: Row::new(iter::once(cells.name).chain(shown)),
            height: 1,
            fold,
            typed_at,
            art,
        }
    }

    fn widths(&self) -> Vec<Constraint> {
        if !self.are_side_by_side {
            return vec![Constraint::Fill(1)];
        }
        let tail = [self.version, self.newer, self.settings, self.source];
        let shown = tail.into_iter().filter(|width| *width > 0);

        iter::once(Constraint::Fill(1))
            .chain(shown.map(Constraint::Length))
            .collect()
    }
}

fn rows_that_fit(heights: &[u16], height: u16) -> usize {
    let mut used = 0;

    heights
        .iter()
        .take_while(|lines| {
            used += **lines;
            used <= height
        })
        .count()
        .max(1)
}

impl TreePage {
    fn keep_in_view(&mut self, height: u16, heights: &[u16]) {
        let Some(last) = heights.len().checked_sub(1) else {
            (self.cursor, self.scroll, self.follows_cursor) = (0, 0, true);
            return;
        };
        self.cursor = self.cursor.min(last);

        if self.follows_cursor {
            let first = column::first_shown(heights, self.cursor, height);
            self.scroll = self.scroll.min(self.cursor).max(first);
            return;
        }
        let last_page = (0..=last)
            .find(|first| rows_that_fit(&heights[*first..], height) == heights.len() - first)
            .unwrap_or(last);
        self.scroll = self.scroll.min(last_page);
        if self.cursor == 0 {
            return;
        }
        let shown = rows_that_fit(&heights[self.scroll..], height);
        self.cursor = self.cursor.clamp(self.scroll, self.scroll + shown - 1);
        self.follows_cursor = true;
    }
}

pub(super) fn draw_art(frame: &mut Frame, x: u16, y: u16, app: &mut App, art: &RowArt) {
    match art {
        RowArt::OfTheMod(key) => draw_beside_a_name(frame, x, y, &mut app.ui, key),
        RowArt::OfTheFile(icon) => {
            let Some(painter) = app.ui.icon_painter() else {
                return;
            };
            let set = app.ui.icons();
            if let Some(picture) = app.ui.art.of(&painter, *icon, set) {
                art::stamp(frame, x, y, picture);
            }
        }
    }
}

pub(super) fn indent_under_the_name(app: &App) -> u16 {
    let depth = app
        .tree
        .rows(&app.pack)
        .get(app.tree.cursor)
        .map_or(0, |row| row.depth);
    let indent = app.ui.icons().icon(Icon::Marked).width() + 2 * depth + UNDER_THE_NAME;

    u16::try_from(indent).unwrap_or(u16::MAX)
}

fn popup_under_the_cursor(app: &App, area: Rect, anchor: Anchor) -> Option<(Rect, DrawFromTheApp)> {
    let popup = app.shown_page().popup()?;

    Some(((popup.place)(app, area, anchor), popup.draw))
}

fn draw_the_name_being_typed(frame: &mut Frame, row: Rect, typed_at: u16, app: &App) {
    let Some(naming) = app.naming() else {
        return;
    };
    let field = Rect {
        x: row.x + typed_at,
        width: row.width.saturating_sub(typed_at),
        height: 1,
        ..row
    };
    let hint = Span::styled(naming.hint().to_owned(), app.ui.colors.dim);
    let cursor = text_field(frame, field, &naming.input, hint, app.ui.colors.accent);
    if field.width > 0 {
        frame.set_cursor_position(cursor);
    }
}

struct DrawnRow {
    widget: Row<'static>,
    height: u16,
    fold: Option<(u16, u16)>,
    typed_at: Option<u16>,
    art: Option<(u16, RowArt)>,
}

struct TreeTable {
    columns: Columns,
    rows: Vec<DrawnRow>,
}

impl TreeTable {
    fn of(app: &App, width: u16) -> Self {
        let filtering = !app.tree.filter.value().is_empty();
        let listed = app.tree.rows(&app.pack);
        let has_formats = listed.iter().any(|row| format_icon(row.entry).is_some());
        let all: Vec<Cells> = listed
            .iter()
            .skip(1)
            .map(|row| cells(app, row, filtering, has_formats))
            .collect();
        let columns = Columns::fitting(&all, width);
        let rows = all
            .into_iter()
            .map(|cells| columns.drawn_row(app, cells, width))
            .collect();

        Self { columns, rows }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let TreeTable { columns, rows } = TreeTable::of(app, area.width);
    let heights: Vec<u16> = iter::once(0)
        .chain(rows.iter().map(|row| row.height))
        .collect();
    app.tree.keep_in_view(area.height, &heights);

    let mut table = Vec::new();
    let mut shown_art = Vec::new();
    let mut selected = None;
    let mut y = area.y;

    let under_the_title = (1..).zip(rows);
    for (index, row) in under_the_title.skip(app.tree.scroll.saturating_sub(1)) {
        if y >= area.bottom() {
            break;
        }
        let place = Rect::new(area.x, y, area.width, row.height).intersection(area);
        y += row.height;
        app.ui.drawn.hits.add(place, ClickTarget::Row(index));
        if index == app.tree.cursor {
            selected = Some((place, row.typed_at));
        }
        if let Some((offset, width)) = row.fold {
            let arrow = Rect::new(area.x + offset, place.y, width, 1).intersection(area);
            app.ui.drawn.hits.add(arrow, ClickTarget::Fold(index));
        }
        if let Some((offset, art)) = row.art {
            if offset + 2 <= place.width {
                shown_art.push((place.x + offset, place.y, art));
            }
        }

        table.push(match app.ui.highlight_of(place, index == app.tree.cursor) {
            Some(highlight) => row.widget.style(highlight),
            None => row.widget,
        });
    }

    let anchor = Anchor {
        row: selected.map_or(Rect { height: 0, ..area }, |(row, _)| row),
        indent: indent_under_the_name(app),
    };
    let popup = popup_under_the_cursor(app, area, anchor);

    frame.render_widget(Table::new(table, columns.widths()).column_spacing(1), area);
    for (x, y, art) in shown_art {
        let is_covered = popup.is_some_and(|(popup, _)| popup.intersects(Rect::new(x, y, 2, 1)));
        if !is_covered {
            draw_art(frame, x, y, app, &art);
        }
    }
    if let Some((row, Some(typed_at))) = selected {
        draw_the_name_being_typed(frame, row, typed_at, app);
    }
    if let Some((place, draw_popup)) = popup {
        draw_popup(frame, place, app);
    }
}

impl Cells {
    fn lay_out(self, colors: &Colors, width: u16) -> Vec<Line<'static>> {
        let mut tail = self.version.spans;
        let newer = Span::styled(self.newer, colors.accent);
        let source = if self.keeps_source_when_narrow {
            self.source
        } else {
            String::new()
        };
        let source = Span::styled(source, colors.dim);
        for part in [vec![newer], self.settings.spans, vec![source]] {
            if part.iter().all(|span| span.content.is_empty()) {
                continue;
            }
            if !tail.is_empty() {
                tail.push(Span::raw(" "));
            }
            tail.extend(part);
        }
        let name = self.name;
        let tail = Line::from(tail);
        let used = name.width() + tail.width();

        if tail.width() == 0 {
            return vec![name];
        }
        if used + 1 < usize::from(width) {
            let mut line = name;
            line.push_span(Span::raw(" ".repeat(usize::from(width) - used)));
            line.spans.extend(tail.spans);

            return vec![line];
        }
        let mut second = vec![Span::raw(" ".repeat(SECOND_LINE_INDENT))];
        second.extend(tail.spans);

        vec![name, Line::from(second)]
    }
}
