use mcman_edit::{Actions, EntryKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::Then;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{disk_path, App, ConfirmRow, Page},
    hits::Target,
    icons::{Icon, IconSet},
    view::{bold, project, rule},
};

#[derive(Clone, Copy)]
pub(super) enum Look {
    Words,
    Button,
    AddButton,
    RemoveButton,
    FarRight,
}

pub struct Hint {
    key: &'static str,
    label: String,
    press: KeyEvent,
    look: Look,
}

impl Hint {
    pub(super) fn new(key: &'static str, label: &str, code: KeyCode, look: Look) -> Self {
        Self {
            key,
            label: label.to_owned(),
            press: KeyEvent::from(code),
            look,
        }
    }

    fn width(&self) -> usize {
        self.key.width() + self.label.width() + 4
    }

    fn line(&self, app: &App) -> Line<'static> {
        let fill = match self.look {
            Look::Words | Look::FarRight => {
                return Line::from(vec![
                    Span::styled(format!(" {}", self.key), bold()),
                    Span::styled(format!(" {}  ", self.label), app.colors.dim),
                ]);
            }
            Look::Button => app.colors.button,
            Look::AddButton => app.colors.add_button,
            Look::RemoveButton => app.colors.remove_button,
        };

        Line::from(vec![
            Span::styled(format!(" {}", self.key), fill.add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {} ", self.label), fill),
        ])
    }
}

struct Hints(IconSet, Vec<Hint>);

impl Hints {
    fn word(&mut self, key: &'static str, label: &str, code: KeyCode) {
        self.1.push(Hint::new(key, label, code, Look::Words));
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
    if current.is_some_and(|entry| app.is_the_pack(&entry.id)) {
        hints.icon("enter", Icon::Details, KeyCode::Enter);
    }
    if let Some(entry) = current.filter(|entry| !entry.kind.holds_entries()) {
        hints.icon("enter", Icon::Details, KeyCode::Enter);
        let is_file = entry.kind == EntryKind::OnDiskFile
            || entry.kind == EntryKind::File
            || entry.addon_kind() == Some(AddonKind::File);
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
            look: Look::Words,
        });
    }
    hints.word("?", "keys", KeyCode::Char('?'));
    hints.icon(",", Icon::Settings, KeyCode::Char(','));
    hints.icon("q", Icon::Quit, KeyCode::Char('q'));
}

fn result_hints(app: &App, hints: &mut Hints) {
    hints.word("enter", "open", KeyCode::Enter);
    let adds = match app.page() {
        Page::Add(add) => add.results.current(),
        Page::Choose(choose) => choose.results.current(),
        _ => None,
    };
    if adds.is_some_and(|found| matches!(found.then, Then::Add(_))) {
        hints.1.push(Hint {
            key: "alt+enter",
            label: hints.0.icon(Icon::Add).to_owned(),
            press: KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT),
            look: Look::Words,
        });
    }
}

fn page_hints(app: &App, hints: &mut Hints) {
    match app.page() {
        Page::Tree if app.held.is_some() => {
            hints.word("enter", "put down", KeyCode::Enter);
            hints.word("esc", "cancel", KeyCode::Esc);
            return;
        }
        Page::Tree => return tree_hints(app, hints),
        Page::Add(_) => {
            hints.word("tab", "source", KeyCode::Tab);
            result_hints(app, hints);
            hints.1.push(Hint {
                key: "^t",
                label: "into".to_owned(),
                press: KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
                look: Look::Words,
            });
        }
        Page::Choose(_) => result_hints(app, hints),
        Page::Confirm(confirm) => match app.confirm_rows().get(confirm.selected) {
            Some(ConfirmRow::Add) => hints.icon("enter", Icon::Add, KeyCode::Enter),
            Some(_) => hints.word("enter", "change", KeyCode::Enter),
            None => {}
        },
        Page::Destination { .. } => hints.word("enter", "choose", KeyCode::Enter),
        Page::Choice { .. } => hints.word("enter", "choose", KeyCode::Enter),
        Page::Side(_) => hints.word("enter", "set", KeyCode::Enter),
        Page::Settings { .. } => hints.word("enter", "change", KeyCode::Enter),
        Page::Pack { .. } | Page::Details(_) | Page::Help { .. } => {
            hints.word("↓", "scroll", KeyCode::Down);
        }
        Page::Project(view) => {
            hints.1.extend(project::actions(app, view));
            hints
                .1
                .push(Hint::new("esc", "back", KeyCode::Esc, Look::FarRight));
            return;
        }
        Page::Preview(_) => {
            hints.word("↓", "scroll", KeyCode::Down);
            hints.word("e", "edit", KeyCode::Char('e'));
        }
        Page::Diff { .. } => {
            hints.icon("y", Icon::Save, KeyCode::Char('y'));
            hints.word("n", "cancel", KeyCode::Char('n'));
            hints.word("↓", "scroll", KeyCode::Down);
        }
    }
    hints.word("esc", "back", KeyCode::Esc);
}

fn hints(app: &App) -> Vec<Hint> {
    let mut hints = Hints(app.icons(), Vec::new());

    if app.asking_to_quit {
        hints.icon("y", Icon::Quit, KeyCode::Char('y'));
        hints.icon("w", Icon::Save, KeyCode::Char('w'));
        hints.word("n", "back", KeyCode::Char('n'));
    } else if app.typing_filter {
        hints.word("enter", "keep", KeyCode::Enter);
        hints.word("esc", "clear", KeyCode::Esc);
    } else {
        page_hints(app, &mut hints);
    }
    if app.icons() == IconSet::Plain {
        for hint in &mut hints.1 {
            hint.key = match hint.key {
                "↓" => "j",
                key => key,
            };
        }
    }

    hints.1
}

pub fn status(app: &App) -> Option<Line<'static>> {
    let icons = app.icons();

    if app.asking_to_quit {
        return Some(Line::styled(" quit without saving?", bold()));
    }
    if app.is_on_tree() && (app.typing_filter || !app.filter.value().is_empty()) {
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
            false => bold(),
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

pub fn height(app: &App, rows: &[Vec<Hint>]) -> usize {
    rows.len() + usize::from(app.project().is_some())
}

pub fn draw(frame: &mut Frame, mut area: Rect, app: &mut App, rows: Vec<Vec<Hint>>) {
    if app.project().is_some() && area.height > 0 {
        rule(frame, Rect { height: 1, ..area }, app);
        area.y += 1;
        area.height -= 1;
    }

    for (line, row) in rows.into_iter().enumerate() {
        let y = area.y + line as u16;
        if y >= area.bottom() {
            break;
        }
        let mut x = area.x;

        for hint in row {
            let width = hint.width() as u16;
            let (left, taken) = match hint.look {
                Look::Words => (x, width),
                Look::Button | Look::AddButton | Look::RemoveButton => (x + 1, width - 1),
                Look::FarRight => ((area.right() + 1).saturating_sub(width).max(x), width),
            };
            let place = Rect::new(left, y, taken, 1).intersection(area);
            let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
            let under = match (hovered, hint.look) {
                (false, _) => Style::new(),
                (true, Look::Words | Look::FarRight) => app.colors.hover,
                (true, _) => Style::new().add_modifier(Modifier::UNDERLINED),
            };
            app.hits.add(place, Target::Key(hint.press));
            frame.render_widget(hint.line(app).style(under), place);
            x += width;
        }
    }
}
