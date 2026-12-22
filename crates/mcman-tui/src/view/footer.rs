use ratatui::{
    style::Style,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Mode},
    view::{bold, dim, ACCENT},
};

type Hint = (&'static str, &'static str);

fn tree_hints(app: &App) -> Vec<Hint> {
    let mut hints = vec![("a", "add")];
    let actions = app
        .current()
        .map(|entry| entry.actions)
        .unwrap_or(mcman_edit::Actions::NONE);
    let updatable = app
        .current()
        .is_some_and(|entry| actions.update && app.newer(entry).is_some());
    let marked = !app.marks.is_empty();

    if updatable || marked {
        hints.push(("u", "update"));
    }
    if actions.remove || marked {
        hints.push(("d", "remove"));
    }
    if actions.relocate && !marked {
        hints.push(("m", "move"));
    }
    if actions.set_side {
        hints.push(("s", "side"));
    }
    if app
        .current()
        .is_some_and(|entry| !entry.kind.holds_entries())
    {
        hints.push(("enter", "details"));
    }
    hints.push(("w", "save"));
    if !app.history.is_empty() {
        hints.push(("^z", "undo"));
    }
    hints.extend([("?", "keys"), ("q", "quit")]);

    hints
}

fn hints(app: &App) -> Vec<Hint> {
    match app.mode {
        Mode::Tree if app.held.is_some() => vec![("enter", "put down"), ("esc", "cancel")],
        Mode::Tree => tree_hints(app),
        Mode::Filter => vec![("enter", "keep"), ("esc", "clear")],
        Mode::Search(_) => vec![("enter", "add"), ("esc", "back")],
        Mode::Side { .. } => vec![("enter", "set"), ("esc", "back")],
        Mode::Details(_) => vec![("↑↓", "scroll"), ("esc", "back")],
        Mode::Diff { .. } => vec![("y", "save"), ("n", "cancel"), ("↑↓", "scroll")],
        Mode::Help => vec![("any key", "back")],
        Mode::ConfirmQuit => vec![("y", "quit"), ("w", "save"), ("n", "back")],
    }
}

fn status(app: &App) -> Option<Line<'static>> {
    if matches!(app.mode, Mode::ConfirmQuit) {
        return Some(Line::styled(" quit without saving?", bold()));
    }
    if matches!(app.mode, Mode::Filter) || !app.filter.value().is_empty() {
        return Some(Line::from(format!(" /{}", app.filter.value())));
    }
    if let Some(busy) = app.busy {
        return Some(Line::styled(format!(" {busy}…"), dim()));
    }

    app.status
        .as_ref()
        .map(|status| Line::styled(format!(" {status}"), Style::new().fg(ACCENT)))
}

fn wrapped(hints: Vec<Hint>, width: u16) -> Vec<Line<'static>> {
    let mut lines = vec![Vec::new()];
    let mut used = 0;

    for (key, label) in hints {
        let needed = key.width() + label.width() + 4;
        if used + needed > usize::from(width) && used > 0 {
            lines.push(Vec::new());
            used = 0;
        }
        used += needed;
        if let Some(line) = lines.last_mut() {
            line.extend([
                Span::styled(format!(" {key}"), bold()),
                Span::styled(format!(" {label}  "), dim()),
            ]);
        }
    }

    lines.into_iter().map(Line::from).collect()
}

/// The status, when there is one, then the keys that do something here.
pub fn lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = status(app).into_iter().collect();
    lines.extend(wrapped(hints(app), width));

    lines
}
