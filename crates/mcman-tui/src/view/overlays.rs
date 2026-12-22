use mcman_edit::Entry;
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, Details, Mode},
    diff::{self, LineKind},
    view::{bold, dim, popup, selected, ACCENT},
};

fn field(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {label:<10}"), dim()),
        Span::raw(value.to_owned()),
    ])
}

fn detail_lines(app: &App, entry: &Entry, details: &Details) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(format!(" {}", app.title(entry)), bold())];
    let info = app.info(entry);

    if let Some(info) = info {
        let page = format!("https://modrinth.com/project/{}", info.slug);
        lines.push(field("page", &page));
    }
    let side = entry.side.own.or(entry.side.inherited);
    lines.push(field("side", side.map_or("both", |side| side.name())));
    for (label, value) in &entry.details {
        lines.push(field(label, value));
    }
    let needed = app.needed_by(entry);
    if !needed.is_empty() {
        lines.push(field("needed by", &needed.join(", ")));
    }
    if entry.modrinth.is_some() {
        lines.push(Line::default());
        lines.extend(release_lines(
            entry,
            info.and_then(|i| i.version_number.as_deref()),
            details,
        ));
    }

    lines
}

fn release_lines(entry: &Entry, held: Option<&str>, details: &Details) -> Vec<Line<'static>> {
    let Some(releases) = &details.releases else {
        return vec![Line::styled(" …", dim())];
    };
    let current = entry.version.as_deref().or(held);

    releases
        .iter()
        .map(|release| {
            let number = &release.release.version_number;
            let is_current = current == Some(number.as_str())
                || current == Some(release.release.version_id.as_str());
            let marker = if is_current { "●" } else { " " };

            Line::from(vec![
                Span::styled(format!(" {marker} "), Style::new().fg(ACCENT)),
                Span::raw(format!("{number}  ")),
                Span::styled(format!("{}  {}", release.date, release.channel), dim()),
            ])
        })
        .collect()
}

fn last_scroll(text: &Paragraph, area: Rect) -> usize {
    text.line_count(area.width)
        .saturating_sub(usize::from(area.height))
}

pub fn details(frame: &mut Frame, area: Rect, app: &mut App) {
    let Mode::Details(details) = &app.mode else {
        return;
    };
    let Some(entry) = Entry::find(&app.entries, &details.id) else {
        return;
    };
    let text = Paragraph::new(detail_lines(app, &entry, details)).wrap(Wrap { trim: false });
    let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);

    if let Mode::Details(details) = &mut app.mode {
        details.scroll = details.scroll.min(last);
        frame.render_widget(text.scroll((details.scroll, 0)), area);
    }
}

pub fn diff(frame: &mut Frame, area: Rect, app: &mut App) {
    let root = app.root().to_owned();
    let Mode::Diff { plan, scroll } = &mut app.mode else {
        return;
    };
    let mut lines: Vec<(LineKind, String)> = plan
        .lock_problem
        .iter()
        .map(|problem| {
            (
                LineKind::Removed,
                format!("mcman.lock not updated: {problem}"),
            )
        })
        .collect();
    lines.extend(diff::lines(&plan.changes, &root));
    let text: Vec<Line> = lines
        .into_iter()
        .map(|(kind, line)| {
            let style = match kind {
                LineKind::File => bold(),
                LineKind::Hunk => dim(),
                LineKind::Added => Style::new().fg(Color::Green),
                LineKind::Removed => Style::new().fg(Color::Red),
                LineKind::Same => Style::new(),
            };

            Line::styled(line, style)
        })
        .collect();

    let text = Paragraph::new(text).wrap(Wrap { trim: false });
    *scroll = (*scroll).min(last_scroll(&text, area));
    let from = u16::try_from(*scroll).unwrap_or(u16::MAX);

    frame.render_widget(text.scroll((from, 0)), area);
}

pub fn side(frame: &mut Frame, area: Rect, app: &App, chosen: usize) {
    let choices = app.document.side_choices();
    let inner = popup(frame, area, 20, choices.len() as u16 + 2, "side");
    let items = choices
        .iter()
        .map(|side| ListItem::new(format!(" {}", side.map_or("inherit", |side| side.name()))));
    let mut state = ListState::default().with_selected(Some(chosen));

    frame.render_stateful_widget(
        List::new(items).highlight_style(selected()),
        inner,
        &mut state,
    );
}

pub fn help(frame: &mut Frame, area: Rect, app: &App) {
    let mut keys = vec![
        ("↑↓ j k", "move the cursor"),
        ("←→ h l", "fold, open"),
        ("space", "mark"),
        ("enter", "details"),
        ("a", "add from Modrinth"),
        ("u", "update"),
        ("d", "remove"),
        ("m", "pick up, put down"),
        ("s", "side"),
        ("/", "filter"),
        ("esc", "cancel"),
        ("ctrl+z", "undo"),
        ("w", "save"),
        ("q", "quit"),
    ];
    if app.document.side_choices().is_empty() {
        keys.retain(|(key, _)| *key != "s");
    }
    let lines: Vec<Line> = keys
        .into_iter()
        .map(|(key, what)| field(key, what))
        .collect();

    frame.render_widget(Paragraph::new(lines), area);
}
