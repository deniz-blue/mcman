use mcman_edit::{Entry, EntryKind};
use mcman_types::Side;
use ratatui::{
    layout::{Position, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{AddonRow, App},
    icons::Icon,
    view::{
        menu::{MenuColumns, MenuRow},
        tree::{contents_of, known_version, with_pin_mark},
    },
};

fn shown_folder(folder: &str) -> String {
    match folder {
        "" => "./".to_owned(),
        folder => format!("{folder}/"),
    }
}

fn yes_or_no(yes: bool) -> &'static str {
    if yes {
        "yes"
    } else {
        "no"
    }
}

fn labelled(app: &App, label: &str, value: Line<'static>, opens: bool) -> MenuRow {
    MenuRow {
        label: Line::styled(label.to_owned(), app.colors.dim),
        value: Some(value),
        opens,
    }
}

fn alone(label: Line<'static>, opens: bool) -> MenuRow {
    MenuRow {
        label,
        value: None,
        opens,
    }
}

fn version_with_marks(app: &App, entry: &Entry) -> Line<'static> {
    let newest = || {
        let word = Span::styled("newest", app.colors.dim);

        entry.follows_newest.then_some(word)
    };
    let number = known_version(app, entry).or_else(newest);
    let mut line = with_pin_mark(app, entry, number);
    if let Some(newer) = app.newer(entry) {
        let newer = app.icons().before(Icon::Newer, &newer.version_number);
        line.push_span(Span::raw(format!("  {newer}")));
    }

    line
}

fn menu_row(app: &App, entry: &Entry, row: &AddonRow) -> MenuRow {
    match row {
        AddonRow::Problem(problem) => alone(Line::styled(problem.clone(), app.colors.bad), false),
        AddonRow::From(written) => {
            let is_folder = entry.kind == EntryKind::CopiedFolder;
            let written = match is_folder {
                true => contents_of(written),
                false => written.clone(),
            };

            labelled(app, "from", Line::raw(written), !is_folder)
        }
        AddonRow::Version(field) => labelled(app, field, version_with_marks(app, entry), true),
        AddonRow::Side => {
            let side = entry.side.own.or(entry.side.inherited);
            let side = side.unwrap_or(Side::Both).name();

            labelled(app, "side", Line::raw(side), true)
        }
        AddonRow::Folder => labelled(app, "folder", Line::raw(shown_folder(&entry.folder)), true),
        AddonRow::Field(field) => {
            let value = match (&field.value, &field.default) {
                (Some(value), _) => Line::raw(value.clone()),
                (None, Some(default)) => Line::styled(default.clone(), app.colors.dim),
                (None, None) => Line::styled("not set", app.colors.dim),
            };

            labelled(app, field.name, value, true)
        }
        AddonRow::Overwrite => {
            let overwrites = entry.overwrite.own.or(entry.overwrite.inherited);
            let value = Line::raw(yes_or_no(overwrites.unwrap_or(true)));

            labelled(app, "overwrite", value, true)
        }
        AddonRow::NeededBy(_, name) => labelled(app, "needed by", Line::raw(name.clone()), false),
        AddonRow::Site(source) => alone(Line::raw(format!("{} page", source.name())), true),
        AddonRow::Remove => alone(Line::styled("Remove", app.colors.bad), false),
    }
}

fn starts_the_last_group(rows: &[AddonRow], at: usize) -> bool {
    let is_last_group = |row: &AddonRow| matches!(row, AddonRow::Site(_) | AddonRow::Remove);

    at > 0 && is_last_group(&rows[at]) && !is_last_group(&rows[at - 1])
}

struct Placed {
    y: u16,
    height: u16,
    row: MenuRow,
    index: Option<usize>,
}

fn placed(app: &App, entry: &Entry, rows: &[AddonRow], width: u16) -> (Vec<Placed>, MenuColumns) {
    let menu: Vec<MenuRow> = rows.iter().map(|row| menu_row(app, entry, row)).collect();
    let columns = MenuColumns::fitting(&menu, width);
    let mut placed: Vec<Placed> = Vec::new();
    let (mut y, mut selectable) = (0, 0);

    for (at, (row, mut shown)) in rows.iter().zip(menu).enumerate() {
        let is_named_above = matches!(row, AddonRow::NeededBy(..))
            && at > 0
            && matches!(rows[at - 1], AddonRow::NeededBy(..));
        if is_named_above {
            shown.label = Line::default();
        }
        if starts_the_last_group(rows, at) {
            y += 1;
        }
        let index = row.is_selectable(entry).then_some(selectable);
        selectable += usize::from(index.is_some());
        let height = columns.rows_taken(&shown);
        placed.push(Placed {
            y,
            height,
            row: shown,
            index,
        });
        y += height;
    }

    (placed, columns)
}

fn draw_typed(frame: &mut Frame, app: &App, columns: MenuColumns, place: Rect) -> Option<Position> {
    let input = &app.addon_page()?.typing.as_ref()?.input;
    let value = columns.value_place(place);
    let skipped = input.visual_scroll(usize::from(value.width.saturating_sub(1)));
    let text = Paragraph::new(input.value())
        .style(app.colors.selected.add_modifier(Modifier::UNDERLINED))
        .scroll((0, u16::try_from(skipped).unwrap_or(u16::MAX)));
    frame.render_widget(ratatui::widgets::Clear, value);
    frame.render_widget(text, value);
    let cursor = input.visual_cursor().saturating_sub(skipped);

    Some(Position::new(
        value.x + u16::try_from(cursor).ok()?,
        value.y,
    ))
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(entry) = app.addon_shown() else {
        return;
    };
    let rows = app.addon_rows(&entry);
    if let Some(AddonRow::Problem(problem)) = rows.first() {
        let problem =
            Paragraph::new(Line::styled(problem.clone(), app.colors.bad)).wrap(Wrap { trim: true });
        let lines = u16::try_from(problem.line_count(area.width)).unwrap_or(u16::MAX);
        frame.render_widget(problem, area);
        let below = Rect {
            y: area.y + (lines + 1).min(area.height),
            height: area.height.saturating_sub(lines + 1),
            ..area
        };

        return draw_menu(frame, below, app, &entry, &rows[1..]);
    }
    draw_menu(frame, area, app, &entry, &rows);
}

fn draw_menu(frame: &mut Frame, area: Rect, app: &mut App, entry: &Entry, rows: &[AddonRow]) {
    let selected = app.addon_page().map_or(0, |page| page.selected);
    let (placed, columns) = placed(app, entry, rows, area.width);
    let selected_ends_at = placed
        .iter()
        .find(|row| row.index == Some(selected))
        .map_or(0, |row| row.y + row.height);
    let scroll = selected_ends_at.saturating_sub(area.height);

    for row in placed {
        if row.y < scroll || row.y - scroll >= area.height {
            continue;
        }
        let place = Rect {
            y: area.y + row.y - scroll,
            height: row.height,
            ..area
        }
        .intersection(area);
        let is_selected = row.index == Some(selected);
        columns.draw(frame, place, app, row.row, row.index, is_selected);
        if is_selected {
            if let Some(cursor) = draw_typed(frame, app, columns, place) {
                frame.set_cursor_position(cursor);
            }
        }
    }
}
