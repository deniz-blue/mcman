use mcman_edit::{Entry, EntryKind};
use ratatui::{
    layout::{Constraint, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Row, Table},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    view::{dim, selected, ACCENT},
};

const NARROW: u16 = 60;
const GAPS: u16 = 4;

struct Cells {
    name: Line<'static>,
    version: Line<'static>,
    newer: &'static str,
    settings: Line<'static>,
    source: String,
}

fn name(app: &App, entry: &Entry, depth: usize, filtering: bool) -> Line<'static> {
    let fold = match entry.kind.holds_entries() {
        true if app.folded.contains(&entry.id) && !filtering => "▸ ",
        true => "▾ ",
        false => "  ",
    };
    let mark = match (
        app.marks.contains(&entry.id),
        app.held.as_ref() == Some(&entry.id),
    ) {
        (_, true) => Span::styled("↕", Style::new().fg(ACCENT)),
        (true, _) => Span::styled("●", Style::new().fg(ACCENT)),
        _ => Span::raw(" "),
    };

    Line::from(vec![
        mark,
        Span::raw("  ".repeat(depth)),
        Span::raw(fold),
        Span::raw(app.title(entry).to_owned()),
    ])
}

fn count(entry: &Entry) -> usize {
    entry
        .children
        .iter()
        .map(|child| match child.kind.holds_entries() {
            true => count(child),
            false => 1,
        })
        .sum()
}

fn version(app: &App, entry: &Entry) -> Line<'static> {
    if entry.kind.holds_entries() {
        return match app.folded.contains(&entry.id) {
            true => Line::styled(count(entry).to_string(), dim()),
            false => Line::default(),
        };
    }
    let number = entry
        .version
        .clone()
        .or_else(|| app.info(entry)?.version_number.clone())
        .unwrap_or_default();

    Line::raw(number)
}

fn settings(entry: &Entry) -> Line<'static> {
    let mut spans = Vec::new();
    let side = |own: Option<mcman_types::Side>| own.map(|side| side.name().to_owned());
    let overwrite =
        |own: Option<bool>| own.map(|yes| if yes { "overwrite" } else { "keep" }.to_owned());
    let pairs = [
        (side(entry.side.own), side(entry.side.inherited)),
        (
            overwrite(entry.overwrite.own),
            overwrite(entry.overwrite.inherited),
        ),
    ];

    for (own, inherited) in pairs {
        let span = match (own, inherited) {
            (Some(own), _) => Span::raw(own),
            (None, Some(inherited)) => Span::styled(inherited, dim()),
            (None, None) => continue,
        };
        if !spans.is_empty() {
            spans.push(Span::raw(" "));
        }
        spans.push(span);
    }

    Line::from(spans)
}

fn cells(app: &App, entry: &Entry, depth: usize, filtering: bool) -> Cells {
    Cells {
        name: name(app, entry, depth, filtering),
        version: version(app, entry),
        newer: match app.newer(entry) {
            Some(_) => "↑",
            None => "",
        },
        settings: settings(entry),
        source: match entry.kind {
            EntryKind::Directory | EntryKind::Group => String::new(),
            EntryKind::Package => "package".to_owned(),
            _ => entry.source.clone(),
        },
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let filtering = !app.filter.value().is_empty();
    let height = usize::from(area.height).max(1);
    app.scroll = app
        .scroll
        .min(app.cursor)
        .max(app.cursor.saturating_sub(height - 1));

    let rows = app.rows();
    let shown: Vec<Cells> = rows
        .iter()
        .skip(app.scroll)
        .take(height)
        .map(|row| cells(app, row.entry, row.depth, filtering))
        .collect();
    let widest = |width: fn(&Cells) -> usize| shown.iter().map(width).max().unwrap_or(0) as u16;
    let narrow = area.width < NARROW;
    let settings = widest(|cells| cells.settings.width());
    let source = if narrow {
        0
    } else {
        widest(|cells| cells.source.width())
    };
    let others = widest(|cells| cells.name.width()) + 1 + settings + source + GAPS;
    let spare = area.width.saturating_sub(others);
    let version = widest(|cells| cells.version.width()).min(spare.max(area.width / 4));
    let cursor = app.cursor - app.scroll;
    let table = shown.into_iter().enumerate().map(|(index, cells)| {
        let row = Row::new([
            cells.name,
            cells.version,
            Line::styled(cells.newer, Style::new().fg(ACCENT)),
            cells.settings,
            Line::styled(cells.source, dim()),
        ]);

        match index == cursor {
            true => row.style(selected()),
            false => row,
        }
    });
    let widths = [
        Constraint::Fill(1),
        Constraint::Length(version),
        Constraint::Length(1),
        Constraint::Length(settings),
        Constraint::Length(source),
    ];

    frame.render_widget(Table::new(table, widths).column_spacing(1), area);
}
