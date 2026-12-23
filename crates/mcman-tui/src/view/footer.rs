use mcman_edit::{Actions, EntryKind};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{disk_path, App, Mode},
    hits::Target,
    icons::{Icon, IconSet},
    view::bold,
};

pub struct Hint {
    key: &'static str,
    label: String,
    press: KeyEvent,
}

impl Hint {
    fn width(&self) -> usize {
        self.key.width() + self.label.width() + 4
    }
}

struct Hints(IconSet, Vec<Hint>);

impl Hints {
    fn word(&mut self, key: &'static str, label: &str, code: KeyCode) {
        self.1.push(Hint {
            key,
            label: label.to_owned(),
            press: KeyEvent::from(code),
        });
    }

    fn icon(&mut self, key: &'static str, icon: Icon, code: KeyCode) {
        let label = self.0.icon(icon);
        self.word(key, label, code);
    }
}

fn tree_hints(app: &App, hints: &mut Hints) {
    let current = app.current();
    let actions = current.map(|entry| entry.actions).unwrap_or(Actions::NONE);
    let updatable = current.is_some_and(|entry| actions.update && app.newer(entry).is_some());
    let marked = !app.marks.is_empty();

    hints.icon("a", Icon::Add, KeyCode::Char('a'));
    if updatable || marked {
        hints.icon("u", Icon::Update, KeyCode::Char('u'));
    }
    if actions.remove || marked {
        hints.icon("d", Icon::Remove, KeyCode::Char('d'));
    }
    if actions.relocate && !marked {
        hints.word("m", "move", KeyCode::Char('m'));
    }
    if !app.chosen_with_a_side().is_empty() {
        hints.word("s", "side", KeyCode::Char('s'));
    }
    if let Some(entry) = current.filter(|entry| !entry.kind.holds_entries()) {
        hints.icon("enter", Icon::Details, KeyCode::Enter);
        let is_file = entry.kind == EntryKind::OnDiskFile
            || entry.kind == EntryKind::File
            || entry.source == "file";
        if is_file && disk_path(entry).is_some() {
            hints.word("e", "edit", KeyCode::Char('e'));
        }
    }
    hints.icon("w", Icon::Save, KeyCode::Char('w'));
    if !app.history.is_empty() {
        hints.1.push(Hint {
            key: "^z",
            label: hints.0.icon(Icon::Undo).to_owned(),
            press: KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
        });
    }
    hints.word("?", "keys", KeyCode::Char('?'));
    hints.icon(",", Icon::Settings, KeyCode::Char(','));
    hints.icon("q", Icon::Quit, KeyCode::Char('q'));
}

fn hints(app: &App) -> Vec<Hint> {
    let mut hints = Hints(app.icons(), Vec::new());

    match app.mode {
        Mode::Tree if app.held.is_some() => {
            hints.word("enter", "put down", KeyCode::Enter);
            hints.word("esc", "cancel", KeyCode::Esc);
        }
        Mode::Tree => tree_hints(app, &mut hints),
        Mode::Filter => {
            hints.word("enter", "keep", KeyCode::Enter);
            hints.word("esc", "clear", KeyCode::Esc);
        }
        Mode::Add(_) => {
            hints.word("tab", "source", KeyCode::Tab);
            hints.icon("enter", Icon::Add, KeyCode::Enter);
            hints.word("esc", "back", KeyCode::Esc);
        }
        Mode::Side { .. } => {
            hints.word("enter", "set", KeyCode::Enter);
            hints.word("esc", "back", KeyCode::Esc);
        }
        Mode::Details(_) | Mode::Help { .. } => {
            hints.word("↓", "scroll", KeyCode::Down);
            hints.word("esc", "back", KeyCode::Esc);
        }
        Mode::Preview(_) => {
            hints.word("↓", "scroll", KeyCode::Down);
            hints.word("e", "edit", KeyCode::Char('e'));
            hints.word("esc", "back", KeyCode::Esc);
        }
        Mode::Settings { .. } => {
            hints.word("→", "change", KeyCode::Right);
            hints.word("esc", "back", KeyCode::Esc);
        }
        Mode::Diff { .. } => {
            hints.icon("y", Icon::Save, KeyCode::Char('y'));
            hints.word("n", "cancel", KeyCode::Char('n'));
            hints.word("↓", "scroll", KeyCode::Down);
        }
        Mode::ConfirmQuit => {
            hints.icon("y", Icon::Quit, KeyCode::Char('y'));
            hints.icon("w", Icon::Save, KeyCode::Char('w'));
            hints.word("n", "back", KeyCode::Char('n'));
        }
    }
    if app.icons() == IconSet::Plain {
        for hint in &mut hints.1 {
            hint.key = match hint.key {
                "↓" => "j",
                "→" => "l",
                key => key,
            };
        }
    }

    hints.1
}

pub fn status(app: &App) -> Option<Line<'static>> {
    let icons = app.icons();

    if matches!(app.mode, Mode::ConfirmQuit) {
        return Some(Line::styled(" quit without saving?", bold()));
    }
    if matches!(app.mode, Mode::Filter) || !app.filter.value().is_empty() {
        let sign = match icons {
            IconSet::Plain => "/",
            _ => icons.icon(Icon::Details),
        };

        return Some(Line::from(format!(" {sign} {}", app.filter.value())));
    }
    if let Some(busy) = app.busy {
        let busy = icons.before(Icon::Busy, busy);

        return Some(Line::styled(format!(" {busy}"), app.colors.dim));
    }

    app.notice.as_ref().map(|notice| {
        let style: Style = match notice.is_problem {
            true => app.colors.bad,
            false => app.colors.accent,
        };

        Line::styled(format!(" {}", notice.text), style)
    })
}

pub fn rows(app: &App, width: u16) -> Vec<Vec<Hint>> {
    let mut rows = vec![Vec::new()];
    let mut used = 0;

    for hint in hints(app) {
        if used + hint.width() > usize::from(width) && used > 0 {
            rows.push(Vec::new());
            used = 0;
        }
        used += hint.width();
        if let Some(row) = rows.last_mut() {
            row.push(hint);
        }
    }

    rows
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<Vec<Hint>>) {
    for (line, row) in rows.into_iter().enumerate() {
        let y = area.y + line as u16;
        if y >= area.bottom() {
            break;
        }
        let mut x = area.x;

        for hint in row {
            let width = hint.width() as u16;
            let place = Rect::new(x, y, width, 1).intersection(area);
            let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
            let under = match hovered {
                true => app.colors.hover,
                false => Style::new(),
            };
            app.hits.add(place, Target::Key(hint.press));
            frame.render_widget(
                Line::from(vec![
                    Span::styled(format!(" {}", hint.key), bold()),
                    Span::styled(format!(" {}  ", hint.label), app.colors.dim),
                ])
                .style(under),
                place,
            );
            x += width;
        }
    }
}
