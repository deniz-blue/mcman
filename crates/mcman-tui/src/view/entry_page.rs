use mcman_edit::{Entry, EntryKind, Field};
use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use ratatui::{
    layout::{Margin, Position, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{contents_summary, App, PageRow, OVERWRITE_PROPERTY},
    icons::Icon,
    view::{
        menu::{MenuColumns, MenuRow},
        minecraft_mark,
        tree::{contents_of, known_version, source_value, with_pin_mark},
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
        is_button: false,
    }
}

fn alone(label: Line<'static>, opens: bool) -> MenuRow {
    MenuRow {
        label,
        value: None,
        opens,
        is_button: false,
    }
}

fn button(label: String) -> MenuRow {
    MenuRow {
        label: Line::raw(label),
        value: None,
        opens: false,
        is_button: true,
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

fn side_of(entry: &Entry) -> &'static str {
    let side = entry.side.own.or(entry.side.inherited);

    side.unwrap_or(Side::Both).name()
}

fn overwrite_of(entry: &Entry) -> &'static str {
    let overwrites = entry.overwrite.own.or(entry.overwrite.inherited);

    yes_or_no(overwrites.unwrap_or(true))
}

fn field_row(app: &App, entry: &Entry, field: &Field) -> MenuRow {
    let shown = |text: &str, is_written: bool| match is_written {
        true => Line::raw(text.to_owned()),
        false => Line::styled(text.to_owned(), app.colors.dim),
    };
    let is_written = field.value.is_some();
    let value = match field.name.as_str() {
        AddonMeta::SIDE_PROPERTY => shown(side_of(entry), is_written),
        OVERWRITE_PROPERTY => shown(overwrite_of(entry), is_written),
        _ => match (&field.value, &field.default) {
            (Some(value), _) => shown(value, true),
            (None, Some(default)) => shown(default, false),
            (None, None) => shown("not set", false),
        },
    };
    let label = field.name.trim_start_matches("meta:");

    labelled(app, label, value, true)
}

fn remove_row(app: &App, entry: &Entry) -> MenuRow {
    let mut words = vec![Span::raw("Remove")];
    if let Some(inside) = contents_summary(entry) {
        words.push(Span::styled(format!(" with {inside}"), app.colors.dim));
    }

    alone(Line::from(words), false)
}

fn after_the_minecraft_mark(app: &App, version: Line<'static>) -> Line<'static> {
    let mut spans = minecraft_mark(app);
    spans.extend(version.spans);

    Line::from(spans)
}

fn menu_row(app: &App, entry: &Entry, row: &PageRow) -> MenuRow {
    match row {
        PageRow::Source { kind, has_page } => {
            let source = source_value(app, *kind, &entry.name, app.is_open(entry));

            labelled(app, "source", source, *has_page)
        }
        PageRow::Problem(problem) => alone(Line::styled(problem.clone(), app.colors.bad), false),
        PageRow::From(written) => {
            let is_folder = entry.kind == EntryKind::CopiedFolder;
            let written = match is_folder {
                true => contents_of(written),
                false => written.clone(),
            };

            labelled(app, "from", Line::raw(written), !is_folder)
        }
        PageRow::Version(field) => labelled(app, field, version_with_marks(app, entry), true),
        PageRow::Minecraft(platform) => {
            let version = after_the_minecraft_mark(app, version_with_marks(app, platform));

            labelled(app, "minecraft", version, true)
        }
        PageRow::Side => labelled(app, "side", Line::raw(side_of(entry)), true),
        PageRow::Folder => labelled(app, "folder", Line::raw(shown_folder(&entry.folder)), true),
        PageRow::Field(field) => field_row(app, entry, field),
        PageRow::Overwrite => labelled(app, "overwrite", Line::raw(overwrite_of(entry)), true),
        PageRow::Info(label @ "minecraft", value) => {
            let version = after_the_minecraft_mark(app, Line::raw(value.clone()));

            labelled(app, label, version, false)
        }
        PageRow::Info(label, value) => labelled(app, label, Line::raw(value.clone()), false),
        PageRow::NeededBy(_, name) => labelled(app, "needed by", Line::raw(name.clone()), false),
        PageRow::Remove => remove_row(app, entry),
        PageRow::OpenInEditor => alone(Line::raw("open in editor"), true),
        PageRow::Update(version) => labelled(app, "update to", Line::raw(version.clone()), true),
        PageRow::Gets(summary) => labelled(app, "gets", Line::raw(summary.clone()), true),
        PageRow::Play => button(app.glyphed("▶", "Play and edit")),
        PageRow::Build => button("Build".to_owned()),
        PageRow::UpdateAll(count) => alone(Line::raw(format!("update all ({count})")), false),
    }
}

fn has_a_gap_above(rows: &[PageRow], at: usize) -> bool {
    let is_last_group = |row: &PageRow| matches!(row, PageRow::Info(..) | PageRow::Remove);
    let is_button = matches!(rows[at], PageRow::Play | PageRow::Build);

    at > 0 && (is_button || is_last_group(&rows[at]) && !is_last_group(&rows[at - 1]))
}

struct Placed {
    y: u16,
    height: u16,
    row: MenuRow,
    index: Option<usize>,
}

type ColumnsFor = fn(&[MenuRow], u16) -> MenuColumns;

fn placed(
    app: &App,
    entry: &Entry,
    rows: &[PageRow],
    width: u16,
    columns_for: ColumnsFor,
) -> (Vec<Placed>, MenuColumns) {
    let menu: Vec<MenuRow> = rows.iter().map(|row| menu_row(app, entry, row)).collect();
    let columns = columns_for(&menu, width);
    let mut placed: Vec<Placed> = Vec::new();
    let (mut y, mut selectable) = (0, 0);

    for (at, (row, mut shown)) in rows.iter().zip(menu).enumerate() {
        let is_named_above = matches!(row, PageRow::NeededBy(..))
            && at > 0
            && matches!(rows[at - 1], PageRow::NeededBy(..));
        if is_named_above {
            shown.label = Line::default();
        }
        if has_a_gap_above(rows, at) {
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
    let input = &app.entry_page()?.typing.as_ref()?.input;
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
    let Some(entry) = app.entry_on_page() else {
        return;
    };
    let selected = app.entry_page().map(|page| page.selected);

    draw_entry(frame, area, app, &entry, selected, MenuColumns::fitting);
}

pub fn draw_entry(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    entry: &Entry,
    selected: Option<usize>,
    columns_for: ColumnsFor,
) {
    let rows = app.rows_of_page(entry);
    let problems: Vec<Line> = rows
        .iter()
        .map_while(|row| match row {
            PageRow::Problem(problem) => Some(Line::styled(problem.clone(), app.colors.bad)),
            _ => None,
        })
        .collect();
    if problems.is_empty() {
        return draw_menu(frame, area, app, entry, &rows, selected, columns_for);
    }
    let rest = &rows[problems.len()..];
    let problems = Paragraph::new(problems).wrap(Wrap { trim: true });
    let beside_the_labels = area.inner(Margin::new(1, 0));
    let lines = problems.line_count(beside_the_labels.width);
    let lines = u16::try_from(lines).unwrap_or(u16::MAX);
    frame.render_widget(problems, beside_the_labels);
    let below = Rect {
        y: area.y + lines.saturating_add(1).min(area.height),
        height: area.height.saturating_sub(lines.saturating_add(1)),
        ..area
    };

    draw_menu(frame, below, app, entry, rest, selected, columns_for);
}

fn draw_menu(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    entry: &Entry,
    rows: &[PageRow],
    selected: Option<usize>,
    columns_for: ColumnsFor,
) {
    let (placed, columns) = placed(app, entry, rows, area.width, columns_for);
    let selected_ends_at = placed
        .iter()
        .find(|row| selected.is_some() && row.index == selected)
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
        let is_selected = selected.is_some() && row.index == selected;
        columns.draw(frame, place, app, row.row, row.index, is_selected);
        if is_selected {
            if let Some(cursor) = draw_typed(frame, app, columns, place) {
                frame.set_cursor_position(cursor);
            }
        }
    }
}
