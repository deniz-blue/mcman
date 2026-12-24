use std::iter;

use ratatui::{
    layout::{Constraint, Rect},
    text::{Line, Span, Text},
    widgets::{Paragraph, Row, Table},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Page},
    art,
    hits::Target,
    icons::Icon,
    view::{
        add_menu, commands, draw_beside_a_name, suggestions,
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

    fn lay_out(&self, app: &App, cells: Cells, width: u16) -> Vec<Line<'static>> {
        let mut tail = cells.version.spans;
        let newer = Span::styled(cells.newer, app.colors.accent);
        let source = match cells.keeps_source_when_narrow {
            true => cells.source,
            false => String::new(),
        };
        let source = Span::styled(source, app.colors.dim);
        for part in [vec![newer], cells.settings.spans, vec![source]] {
            if part.iter().all(|span| span.content.is_empty()) {
                continue;
            }
            if !tail.is_empty() {
                tail.push(Span::raw(" "));
            }
            tail.extend(part);
        }
        let name = cells.name;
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

    fn row(&self, app: &App, cells: Cells, width: u16) -> (Row<'static>, u16) {
        if !self.are_side_by_side {
            let lines = self.lay_out(app, cells, width);
            let height = lines.len() as u16;

            return (Row::new([Text::from(lines)]).height(height), height);
        }
        let source_style = match cells.is_copied {
            true => app.colors.from_disk,
            false => app.colors.dim,
        };
        let tail = [
            (self.version, cells.version.right_aligned()),
            (self.newer, Line::styled(cells.newer, app.colors.accent)),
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
        (app.cursor, app.scroll, app.follows_cursor) = (0, 0, true);
        return;
    };
    app.cursor = app.cursor.min(last);

    if app.follows_cursor {
        app.scroll = app.scroll.min(app.cursor);
        while app.scroll < app.cursor
            && heights[app.scroll..=app.cursor].iter().sum::<u16>() > height
        {
            app.scroll += 1;
        }
        return;
    }
    let last_page = (0..=last)
        .find(|first| rows_that_fit(&heights[*first..], height) == heights.len() - first)
        .unwrap_or(last);
    app.scroll = app.scroll.min(last_page);
    if app.cursor == 0 {
        return;
    }
    let shown = rows_that_fit(&heights[app.scroll..], height);
    app.cursor = app.cursor.clamp(app.scroll, app.scroll + shown - 1);
    app.follows_cursor = true;
}

pub(super) fn draw_art(frame: &mut Frame, x: u16, y: u16, app: &mut App, art: &RowArt) {
    match art {
        RowArt::OfTheMod(key) => draw_beside_a_name(frame, x, y, app, key),
        RowArt::OfTheFile(drawing) => {
            let Some(painter) = app.icon_painter() else {
                return;
            };
            let set = app.icons();
            if let Some(picture) = app.art.of(&painter, *drawing, set) {
                art::stamp(frame, x, y, picture);
            }
        }
    }
}

pub(super) fn indent_under_the_name(app: &App) -> u16 {
    let depth = app.rows().get(app.cursor).map_or(0, |row| row.depth);
    let indent = app.icons().icon(Icon::Marked).width() + 2 * depth + UNDER_THE_NAME;

    u16::try_from(indent).unwrap_or(u16::MAX)
}

type DrawPopup = fn(&mut Frame, Rect, &mut App);

fn popup_under_the_cursor(
    app: &App,
    area: Rect,
    row: Rect,
    indent: u16,
) -> Option<(Rect, DrawPopup)> {
    match app.page() {
        Page::AddMenu(_) => Some((add_menu::place(app, area, row, indent), add_menu::draw)),
        Page::Commands(_) => Some((commands::place(app, area), commands::draw)),
        Page::Naming(naming) if !naming.suggestions().is_empty() => Some((
            suggestions::place(app, area, row, indent),
            suggestions::draw,
        )),
        _ => None,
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
    let room = usize::from(field.width).saturating_sub(1);
    let scroll = naming.input.visual_scroll(room);
    let shown = match naming.input.value() {
        "" => Line::styled(naming.hint().to_owned(), app.colors.dim),
        value => Line::styled(value.to_owned(), app.colors.accent),
    };
    let across = u16::try_from(scroll).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(shown).scroll((0, across)), field);

    let cursor = naming.input.visual_cursor().saturating_sub(scroll) as u16;
    if field.width > 0 {
        frame.set_cursor_position((field.x + cursor, field.y));
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let filtering = !app.filter.value().is_empty();
    let rows = app.rows();
    let has_formats = rows.iter().any(|row| format_icon(row.entry).is_some());
    let all: Vec<Cells> = rows
        .iter()
        .skip(1)
        .map(|row| cells(app, row, filtering, has_formats))
        .collect();
    let columns = Columns::fitting(&all, area.width);
    let folds: Vec<Option<(u16, u16)>> = all.iter().map(|cells| cells.fold).collect();
    let typed: Vec<Option<u16>> = all.iter().map(|cells| cells.typed_at).collect();
    let mut all = all;
    let arts: Vec<Option<(u16, RowArt)>> = all.iter_mut().map(|cells| cells.art.take()).collect();
    let (rows, row_heights): (Vec<Row>, Vec<u16>) = all
        .into_iter()
        .map(|cells| columns.row(app, cells, area.width))
        .unzip();
    let heights: Vec<u16> = std::iter::once(0).chain(row_heights).collect();
    keep_in_view(app, area.height, &heights);

    let mut table = Vec::new();
    let mut shown_art = Vec::new();
    let mut selected_row = None;
    let mut y = area.y;

    let under_the_title = (1..).zip(rows);
    for (index, row) in under_the_title.skip(app.scroll.saturating_sub(1)) {
        if y >= area.bottom() {
            break;
        }
        let place = Rect::new(area.x, y, area.width, heights[index]).intersection(area);
        y += heights[index];
        app.hits.add(place, Target::Row(index));
        if index == app.cursor {
            selected_row = Some(place);
        }
        if let Some((offset, width)) = folds[index - 1] {
            let arrow = Rect::new(area.x + offset, place.y, width, 1);
            app.hits.add(arrow.intersection(area), Target::Fold(index));
        }
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        if let Some((offset, art)) = &arts[index - 1] {
            if offset + 2 <= place.width {
                shown_art.push((place.x + offset, place.y, art));
            }
        }

        table.push(match (index == app.cursor, hovered) {
            (true, _) => row.style(app.colors.selected),
            (_, true) => row.style(app.colors.hover),
            _ => row,
        });
    }

    let row = selected_row.unwrap_or(Rect { height: 0, ..area });
    let popup = popup_under_the_cursor(app, area, row, indent_under_the_name(app));

    frame.render_widget(Table::new(table, columns.widths()).column_spacing(1), area);
    for (x, y, art) in shown_art {
        let is_covered = popup.is_some_and(|(popup, _)| popup.intersects(Rect::new(x, y, 2, 1)));
        if !is_covered {
            draw_art(frame, x, y, app, art);
        }
    }
    let typed_at = app.cursor.checked_sub(1).and_then(|at| *typed.get(at)?);
    if let Some((row, typed_at)) = selected_row.zip(typed_at) {
        draw_the_name_being_typed(frame, row, typed_at, app);
    }
    if let Some((place, draw_popup)) = popup {
        draw_popup(frame, place, app);
    }
}
