use std::iter;

use ratatui::{
    layout::{Constraint, Rect},
    text::{Line, Span, Text},
    widgets::{Row, Table},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Page},
    art,
    colors::Colors,
    hits::ClickTarget,
    icons::Icon,
    view::{
        add_menu, column, commands, draw_beside_a_name,
        popup::Anchor,
        suggestions, text_field,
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

    fn row(&self, app: &App, cells: Cells, width: u16) -> (Row<'static>, u16) {
        if !self.are_side_by_side {
            let lines = cells.lay_out(&app.ui.colors, width);
            let height = lines.len() as u16;

            return (Row::new([Text::from(lines)]).height(height), height);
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

        (Row::new(iter::once(cells.name).chain(shown)), 1)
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

fn keep_in_view(app: &mut App, height: u16, heights: &[u16]) {
    let Some(last) = heights.len().checked_sub(1) else {
        (app.tree.cursor, app.tree.scroll, app.tree.follows_cursor) = (0, 0, true);
        return;
    };
    app.tree.cursor = app.tree.cursor.min(last);

    if app.tree.follows_cursor {
        let first = column::first_shown(heights, app.tree.cursor, height);
        app.tree.scroll = app.tree.scroll.min(app.tree.cursor).max(first);
        return;
    }
    let last_page = (0..=last)
        .find(|first| rows_that_fit(&heights[*first..], height) == heights.len() - first)
        .unwrap_or(last);
    app.tree.scroll = app.tree.scroll.min(last_page);
    if app.tree.cursor == 0 {
        return;
    }
    let shown = rows_that_fit(&heights[app.tree.scroll..], height);
    app.tree.cursor = app
        .tree
        .cursor
        .clamp(app.tree.scroll, app.tree.scroll + shown - 1);
    app.tree.follows_cursor = true;
}

pub(super) fn draw_art(frame: &mut Frame, x: u16, y: u16, app: &mut App, art: &RowArt) {
    match art {
        RowArt::OfTheMod(key) => draw_beside_a_name(frame, x, y, &mut app.ui, key),
        RowArt::OfTheFile(drawing) => {
            let Some(painter) = app.ui.icon_painter() else {
                return;
            };
            let set = app.ui.icons();
            if let Some(picture) = app.ui.art.of(&painter, *drawing, set) {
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

type DrawPopup = fn(&mut Frame, Rect, &mut App);

fn popup_under_the_cursor(app: &App, area: Rect, anchor: Anchor) -> Option<(Rect, DrawPopup)> {
    match app.page() {
        Page::AddMenu(_) => Some((add_menu::place(app, area, anchor), add_menu::draw)),
        Page::Commands(_) => Some((commands::place(app, area), commands::draw)),
        Page::Naming(naming) if !naming.suggestions().is_empty() => {
            Some((suggestions::place(app, area, anchor), suggestions::draw))
        }
        Page::Tree
        | Page::Details(_)
        | Page::Entry(_)
        | Page::Naming(_)
        | Page::Play(_)
        | Page::Pick(_)
        | Page::Project(_)
        | Page::Preview(_)
        | Page::Add(_)
        | Page::Choose(_)
        | Page::Confirm(_)
        | Page::Destination(_)
        | Page::Diff { .. }
        | Page::Help(_)
        | Page::Settings(_)
        | Page::SettingChoice(_)
        | Page::Findings(_)
        | Page::SaveAs(_) => None,
    }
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

struct TreeTable {
    columns: Columns,
    rows: Vec<Row<'static>>,
    heights: Vec<u16>,
    folds: Vec<Option<(u16, u16)>>,
    typed: Vec<Option<u16>>,
    arts: Vec<Option<(u16, RowArt)>>,
}

impl TreeTable {
    fn of(app: &App, width: u16) -> Self {
        let filtering = !app.tree.filter.value().is_empty();
        let rows = app.tree.rows(&app.pack);
        let has_formats = rows.iter().any(|row| format_icon(row.entry).is_some());
        let mut all: Vec<Cells> = rows
            .iter()
            .skip(1)
            .map(|row| cells(app, row, filtering, has_formats))
            .collect();
        let columns = Columns::fitting(&all, width);
        let folds = all.iter().map(|cells| cells.fold).collect();
        let typed = all.iter().map(|cells| cells.typed_at).collect();
        let arts = all.iter_mut().map(|cells| cells.art.take()).collect();
        let (rows, row_heights): (Vec<Row>, Vec<u16>) = all
            .into_iter()
            .map(|cells| columns.row(app, cells, width))
            .unzip();

        Self {
            columns,
            rows,
            heights: std::iter::once(0).chain(row_heights).collect(),
            folds,
            typed,
            arts,
        }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let TreeTable {
        columns,
        rows,
        heights,
        folds,
        typed,
        arts,
    } = TreeTable::of(app, area.width);
    keep_in_view(app, area.height, &heights);

    let mut table = Vec::new();
    let mut shown_art = Vec::new();
    let mut selected_row = None;
    let mut y = area.y;

    let under_the_title = (1..).zip(rows);
    for (index, row) in under_the_title.skip(app.tree.scroll.saturating_sub(1)) {
        if y >= area.bottom() {
            break;
        }
        let place = Rect::new(area.x, y, area.width, heights[index]).intersection(area);
        y += heights[index];
        app.ui.hits.add(place, ClickTarget::Row(index));
        if index == app.tree.cursor {
            selected_row = Some(place);
        }
        if let Some((offset, width)) = folds[index - 1] {
            let arrow = Rect::new(area.x + offset, place.y, width, 1).intersection(area);
            app.ui.hits.add(arrow, ClickTarget::Fold(index));
        }
        let hovered = app
            .ui
            .pointer
            .is_some_and(|pointer| place.contains(pointer));
        if let Some((offset, art)) = &arts[index - 1] {
            if offset + 2 <= place.width {
                shown_art.push((place.x + offset, place.y, art));
            }
        }

        table.push(match (index == app.tree.cursor, hovered) {
            (true, _) => row.style(app.ui.colors.selected),
            (_, true) => row.style(app.ui.colors.hover),
            _ => row,
        });
    }

    let row = selected_row.unwrap_or(Rect { height: 0, ..area });
    let anchor = Anchor {
        row,
        indent: indent_under_the_name(app),
    };
    let popup = popup_under_the_cursor(app, area, anchor);

    frame.render_widget(Table::new(table, columns.widths()).column_spacing(1), area);
    for (x, y, art) in shown_art {
        let is_covered = popup.is_some_and(|(popup, _)| popup.intersects(Rect::new(x, y, 2, 1)));
        if !is_covered {
            draw_art(frame, x, y, app, art);
        }
    }
    let typed_at = app
        .tree
        .cursor
        .checked_sub(1)
        .and_then(|at| *typed.get(at)?);
    if let Some((row, typed_at)) = selected_row.zip(typed_at) {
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
