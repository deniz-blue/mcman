use mcman_edit::{Entry, Release};
use mcman_ops::editing::Then;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span, Text},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{
        commands::{UserCommand, ADD, BUILD, DELETE, EDIT, PLAY, QUIT, SAVE_AS, SIDE, UPDATE},
        is_a_client_target, is_a_target, AddFocus, App, ConfirmRow, Game, Page, PlayFocus,
        PlayView, ProjectFocus, ProjectView, Tab,
    },
    hits::Target,
    icons::{Icon, IconSet},
    view::{bold, controls::underlining},
};

pub struct Hint {
    key: &'static str,
    label: String,
    press: KeyEvent,
}

impl Hint {
    fn letter_in_the_label(&self) -> Option<char> {
        let mut key = self.key.chars();
        let (Some(letter), None) = (key.next(), key.next()) else {
            return None;
        };
        let is_in_the_label = self
            .label
            .chars()
            .any(|one| one.eq_ignore_ascii_case(&letter));

        (letter.is_ascii_lowercase() && is_in_the_label).then_some(letter)
    }

    fn width(&self) -> usize {
        match self.letter_in_the_label() {
            Some(_) => self.label.width() + 3,
            None => self.key.width() + self.label.width() + 4,
        }
    }

    fn spans(&self, app: &App) -> Vec<Span<'static>> {
        let Some(letter) = self.letter_in_the_label() else {
            return vec![
                Span::styled(format!(" {}", self.key), bold()),
                Span::styled(format!(" {}  ", self.label), app.colors.dim),
            ];
        };
        let mut spans = underlining(&self.label, Some(letter), app.colors.dim);
        for span in &mut spans {
            if span.style.add_modifier.contains(Modifier::UNDERLINED) {
                span.style = bold().add_modifier(Modifier::UNDERLINED);
            }
        }
        spans.insert(0, Span::raw(" "));
        spans.push(Span::raw("  "));

        spans
    }
}

#[derive(Default)]
struct Hints(Vec<Hint>);

impl Hints {
    fn key(&mut self, key: &'static str, label: &str, press: KeyEvent) {
        self.0.push(Hint {
            key,
            label: label.to_owned(),
            press,
        });
    }

    fn word(&mut self, key: &'static str, label: &str, code: KeyCode) {
        self.key(key, label, KeyEvent::from(code));
    }

    fn control(&mut self, key: &'static str, label: &str, letter: char) {
        let press = KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
        self.key(key, label, press);
    }

    fn command(&mut self, command: &UserCommand, label: &str) {
        if let Some(shortcut) = command.shortcuts.iter().find(|one| one.is_a_letter()) {
            self.key(shortcut.shown, label, shortcut.press());
        }
    }

    fn save(&mut self, app: &App) {
        if app.is_unsaved() && !app.is_browsing() {
            self.control("ctrl+s", "save", 's');
            if app.document.can_be_saved_as() {
                self.command(&SAVE_AS, "save as");
            }
        }
    }
}

fn tree_hints(app: &App, hints: &mut Hints) {
    let current = app.current();
    let removes = current.is_some_and(|entry| entry.actions.remove) || !app.marks.is_empty();

    if let Some(entry) = current {
        let folds = app.can_fold(entry);
        let is_the_pack = app.is_the_pack(&entry.id);
        let enter = match (folds, app.is_open(entry)) {
            (false, _) if is_the_pack => "edit",
            (false, _) => "open",
            (true, true) => "fold",
            (true, false) => "unfold",
        };
        let enters_the_panel =
            !folds && !is_the_pack && app.has_panel() && app.has_its_own_page(entry);
        match enters_the_panel {
            true => hints.word("→", "edit", KeyCode::Right),
            false => hints.word("enter", enter, KeyCode::Enter),
        }
        if folds && app.has_its_own_page(entry) {
            hints.command(&EDIT, "edit");
        }
        target_hints(entry, hints);
    }
    hints.command(&ADD, "add");
    if !app.marks.is_empty() {
        if app.updatable().iter().any(|id| app.marks.contains(id)) {
            hints.command(&UPDATE, "update");
        }
        if !app.chosen_with_a_side().is_empty() {
            hints.command(&SIDE, "side");
        }
    }
    if removes {
        hints.command(&DELETE, "delete");
    }
    hints.save(app);
    hints.word("?", "keys", KeyCode::Char('?'));
}

fn target_hints(entry: &Entry, hints: &mut Hints) {
    if is_a_client_target(entry) {
        hints.command(&PLAY, "play");
    }
    if is_a_target(entry) {
        hints.command(&BUILD, "build");
    }
}

fn play_hints(app: &App, hints: &mut Hints) {
    match app.play_page().map(|page| &page.view) {
        Some(PlayView::Choosing(_)) => {
            hints.word("enter", "choose", KeyCode::Enter);
            hints.word("type", "to search", KeyCode::Null);
        }
        Some(PlayView::Playing(session)) => {
            if let Some(PlayFocus::Change(_) | PlayFocus::File(_)) = session.selected() {
                hints.word("space", "pick", KeyCode::Char(' '));
                let count = session.picked_count();
                if count > 0 {
                    hints.word("enter", &format!("pull {count}"), KeyCode::Enter);
                }
            }
            if matches!(session.game, Game::Running(_)) {
                let press = KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT);
                hints.key("K", "kill", press);
            }
        }
        _ => {}
    }
}

fn result_hints(app: &App, hints: &mut Hints) {
    let adds = match app.page() {
        Page::Add(add) => add.results.current(),
        Page::Choose(choose) => choose.results.current(),
        _ => None,
    };
    let Some(found) = adds else {
        return;
    };
    let opens = match found.then {
        Then::Download(_) => "download",
        _ => "open",
    };
    hints.word("enter", opens, KeyCode::Enter);
    if matches!(found.then, Then::Add(_)) && found.can_be_added && !app.is_browsing() {
        let press = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
        hints.key("alt+enter", "add", press);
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
        true => hints.command(&QUIT, "quit"),
        false => hints.word("?", "keys", KeyCode::Char('?')),
    }
}

fn page_hints(app: &App, hints: &mut Hints) {
    if app.value_menu.is_some() {
        hints.word("enter", "choose", KeyCode::Enter);
        hints.word("esc", "close", KeyCode::Esc);
        return;
    }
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
            hints.control("ctrl+t", "into", 't');
        }
        Page::Choose(_) => result_hints(app, hints),
        Page::Confirm(confirm) => match app.confirm_rows().get(confirm.selected) {
            Some(ConfirmRow::Add) => hints.word("enter", "add", KeyCode::Enter),
            Some(_) => hints.word("enter", "change", KeyCode::Enter),
            None => {}
        },
        Page::Destination { .. } => hints.word("enter", "choose", KeyCode::Enter),
        Page::Choice { .. } => hints.word("enter", "choose", KeyCode::Enter),
        Page::Settings { .. } => hints.word("enter", "change", KeyCode::Enter),
        Page::Commands(_) => {
            hints.word("enter", "run", KeyCode::Enter);
            hints.word("esc", "close", KeyCode::Esc);
            return;
        }
        Page::Details(_) | Page::Help { .. } | Page::Findings { .. } => scroll_hint(app, hints),
        Page::Project(view) => project_hints(app, view, hints),
        Page::Entry(page) if page.typing.is_some() => {
            hints.word("enter", "set", KeyCode::Enter);
            hints.word("esc", "cancel", KeyCode::Esc);
            return;
        }
        Page::Entry(_) => {
            if app
                .entry_on_page()
                .is_some_and(|entry| entry.actions.remove)
            {
                hints.command(&DELETE, "delete");
            }
            if let Some(entry) = app.entry_on_page() {
                target_hints(&entry, hints);
            }
            hints.save(app);
            hints.word("?", "keys", KeyCode::Char('?'));
        }
        Page::Play(_) => play_hints(app, hints),
        Page::AddMenu(_) => {
            hints.word("enter", "choose", KeyCode::Enter);
            hints.word("esc", "close", KeyCode::Esc);
            return;
        }
        Page::Naming(naming) => {
            hints.word("enter", "create", KeyCode::Enter);
            if !naming.suggestions().is_empty() {
                hints.word("tab", "complete", KeyCode::Tab);
            }
            hints.word("esc", "cancel", KeyCode::Esc);
            return;
        }
        Page::Pick(_) => hints.word("enter", "choose", KeyCode::Enter),
        Page::Preview(_) => hints.word("?", "keys", KeyCode::Char('?')),
        Page::SaveAs(page) => {
            let words = match page.left_behind.is_empty() {
                true => "save",
                false => "save anyway",
            };
            hints.word("enter", words, KeyCode::Enter);
            hints.word("esc", "cancel", KeyCode::Esc);
            scroll_hint(app, hints);
            return;
        }
        Page::Diff { .. } => {
            hints.control("ctrl+s", "save", 's');
            hints.word("esc", "cancel", KeyCode::Esc);
            scroll_hint(app, hints);
            return;
        }
    }
    hints.word("esc", "back", KeyCode::Esc);
}

fn scroll_hint(app: &App, hints: &mut Hints) {
    if app.page_can_scroll {
        hints.word("↓", "scroll", KeyCode::Down);
    }
}

fn hints(app: &App) -> Vec<Hint> {
    let mut hints = Hints::default();

    if app.asking_before_editing.is_some() {
        hints.word("y", "proceed", KeyCode::Char('y'));
        hints.word("n", "quit", KeyCode::Char('n'));
    } else if app.asking_to_quit {
        hints.word("s", "save", KeyCode::Char('s'));
        hints.word("d", "don't save", KeyCode::Char('d'));
        hints.word("esc", "cancel", KeyCode::Esc);
    } else if app.typing_filter {
        hints.word("enter", "keep", KeyCode::Enter);
        hints.word("esc", "clear", KeyCode::Esc);
    } else {
        page_hints(app, &mut hints);
    }
    if app.icons() == IconSet::Plain {
        for hint in &mut hints.0 {
            hint.key = match hint.key {
                "↓" => "j",
                "→" => "l",
                key => key,
            };
        }
    }

    hints.0
}

pub fn status(app: &App) -> Option<Text<'static>> {
    let icons = app.icons();

    if let Some(question) = app.asking_before_editing {
        return Some(Text::styled(format!(" {question}"), bold()));
    }
    if app.asking_to_quit {
        return Some(Text::styled(" unsaved changes", bold()));
    }
    if app.shows_the_tree() && (app.typing_filter || !app.filter.value().is_empty()) {
        let sign = match icons {
            IconSet::Plain => "/",
            _ => icons.icon(Icon::Details),
        };

        return Some(Text::from(format!(" {sign} {}", app.filter.value())));
    }
    if let Some(busy) = app.busy {
        let busy = icons.before(Icon::Busy, busy);

        return Some(Text::styled(format!(" {busy}"), app.colors.dim));
    }

    app.notice.as_ref().map(|notice| {
        let style: Style = match notice.is_problem {
            true => app.colors.bad,
            false => bold(),
        };

        Text::styled(format!(" {}", notice.text), style)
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
            frame.render_widget(Line::from(hint.spans(app)).style(under), place);
            x += width;
        }
    }
}
