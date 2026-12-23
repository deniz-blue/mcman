use mcman_edit::{Actions, EntryKind, Release};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::Then;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{disk_path, AddFocus, App, ConfirmRow, Page, ProjectFocus, ProjectView, Tab},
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
    let opens = current.is_some_and(|entry| {
        app.is_the_pack(&entry.id) || app.has_its_own_page(entry) || !entry.holds_entries()
    });
    if opens {
        hints.icon("enter", Icon::Details, KeyCode::Enter);
    }
    if current.is_some_and(|entry| app.can_rename(entry) && app.has_its_own_page(entry)) {
        hints.word("r", "rename", KeyCode::Char('r'));
    }
    if let Some(entry) = current.filter(|entry| !entry.holds_entries()) {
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
        });
    }
    hints.word("?", "keys", KeyCode::Char('?'));
    hints.icon(",", Icon::Settings, KeyCode::Char(','));
    hints.icon("q", Icon::Quit, KeyCode::Char('q'));
}

fn result_hints(app: &App, hints: &mut Hints) {
    let adds = match app.page() {
        Page::Add(add) => add.results.current(),
        Page::Choose(choose) => choose.results.current(),
        _ => None,
    };
    let opens = match adds.map(|found| &found.then) {
        Some(Then::Download(_)) => "download",
        _ => "open",
    };
    hints.word("enter", opens, KeyCode::Enter);
    if adds.is_some_and(|found| matches!(found.then, Then::Add(_))) && !app.is_browsing() {
        hints.1.push(Hint {
            key: "alt+enter",
            label: hints.0.icon(Icon::Add).to_owned(),
            press: KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT),
        });
    }
}

fn listed_release<'a>(app: &App, view: &'a ProjectView) -> Option<&'a Release> {
    let is_listed = view.tab == Tab::Versions && app.project_focus(view) == ProjectFocus::Body;
    if !is_listed {
        return None;
    }
    match app.is_browsing() {
        true => {
            let release = view.loaded()?.releases.get(view.version)?;

            Some(&release.dated.release)
        }
        false => app.release_to_use(view),
    }
}

fn project_hints(app: &App, view: &ProjectView, hints: &mut Hints) {
    if let Some(release) = listed_release(app, view) {
        let verb = match (app.is_browsing(), app.entry_shown(view)) {
            (true, _) => "download",
            (false, Some(_)) => "use",
            (false, None) => "add",
        };
        let label = format!("{verb} {}", release.version_number);
        hints.word("enter", &label, KeyCode::Enter);
    }
    match app.is_browsing() {
        true => hints.icon("q", Icon::Quit, KeyCode::Char('q')),
        false => hints.word("?", "keys", KeyCode::Char('?')),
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
        Page::Add(add) => {
            if add.focused() != AddFocus::Types {
                result_hints(app, hints);
            }
            if app.is_browsing() {
                return hints.word("esc", "quit", KeyCode::Esc);
            }
            hints.1.push(Hint {
                key: "^t",
                label: "into".to_owned(),
                press: KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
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
        Page::Project(view) => project_hints(app, view, hints),
        Page::Entry(page) if page.typing.is_some() => {
            hints.word("enter", "save", KeyCode::Enter);
            hints.word("esc", "cancel", KeyCode::Esc);
            return;
        }
        Page::Entry(_) => hints.word("?", "keys", KeyCode::Char('?')),
        Page::Pick(_) => hints.word("enter", "choose", KeyCode::Enter),
        Page::Preview(_) => {
            hints.word("e", "edit", KeyCode::Char('e'));
            hints.word("?", "keys", KeyCode::Char('?'));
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
