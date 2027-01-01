use mcman_edit::ReleaseFile;
use mcman_editing::find::{NextStep, SearchResult};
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
        commands::{Screen, Shortcut, UserCommand, QUIT, TREE_FOOTER_COMMANDS},
        App, Game, Naming, PlayFocus, PlayView, ProjectFocus, ProjectView, SaveAsPage, Tab,
    },
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{bold, controls::underlining},
};

pub struct KeyHint {
    key: &'static str,
    label: String,
    press: KeyEvent,
}

impl KeyHint {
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
                Span::styled(format!(" {}  ", self.label), app.ui.colors.dim),
            ];
        };
        let mut spans = underlining(&self.label, Some(letter), app.ui.colors.dim);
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
pub(crate) struct Hints(Vec<KeyHint>);

impl Hints {
    pub(crate) fn key(&mut self, key: &'static str, label: &str, press: KeyEvent) {
        self.0.push(KeyHint {
            key,
            label: label.to_owned(),
            press,
        });
    }

    pub(crate) fn word(&mut self, key: &'static str, label: &str, code: KeyCode) {
        self.key(key, label, KeyEvent::from(code));
    }

    pub(crate) fn back(&mut self) {
        self.word("esc", "back", KeyCode::Esc);
    }

    pub(crate) fn enter_and_esc(&mut self, on_enter: &str, on_esc: &str) {
        self.word("enter", on_enter, KeyCode::Enter);
        self.word("esc", on_esc, KeyCode::Esc);
    }

    pub(crate) fn control(&mut self, key: &'static str, label: &str, letter: char) {
        let press = KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
        self.key(key, label, press);
    }

    pub(crate) fn listed(&mut self, keys: impl Iterator<Item = (&'static Shortcut, &'static str)>) {
        for (shortcut, words) in keys {
            self.key(shortcut.shown, words, shortcut.press());
        }
    }

    pub(crate) fn command(&mut self, command: &UserCommand, label: &str) {
        if let Some(shortcut) = command.shortcuts.iter().find(|one| one.is_a_character()) {
            self.key(shortcut.shown, label, shortcut.press());
        }
    }
}

pub(crate) fn command_hints(app: &App, screen: Screen, listed: &[&UserCommand], hints: &mut Hints) {
    for command in listed
        .iter()
        .filter(|command| command.is_in_the_footer(app, screen))
    {
        hints.command(command, &command.name.to_lowercase());
    }
}

pub(crate) fn tree_hints(app: &App, hints: &mut Hints) {
    if let Some(entry) = app.current() {
        let folds = app.pack.can_fold(entry);
        let is_the_pack = app.pack.is_the_pack(&entry.id);
        let enter = match (folds, app.tree.is_open(entry)) {
            (false, _) if is_the_pack => "edit",
            (false, _) => "open",
            (true, true) => "fold",
            (true, false) => "unfold",
        };
        let enters_the_panel =
            !folds && !is_the_pack && app.has_panel() && app.pack.has_its_own_page(entry);
        if enters_the_panel {
            hints.word("→", "edit", KeyCode::Right);
        } else {
            hints.word("enter", enter, KeyCode::Enter);
        }
    }
    command_hints(app, Screen::Tree, &TREE_FOOTER_COMMANDS, hints);
}

pub(crate) fn play_hints(app: &App, hints: &mut Hints) {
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

pub(crate) fn result_hints(app: &App, found: Option<&SearchResult>, hints: &mut Hints) {
    let Some(found) = found else {
        return;
    };
    let opens = match found.next_step {
        NextStep::Download(_) => "download",
        NextStep::Add(_) | NextStep::Open(_) | NextStep::Type(_) => "open",
    };
    hints.word("enter", opens, KeyCode::Enter);
    if matches!(found.next_step, NextStep::Add(_)) && found.can_be_added && !app.pack.is_browsing()
    {
        let press = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
        hints.key("alt+enter", "add", press);
    }
}

fn listed_release<'a>(app: &App, view: &'a ProjectView) -> Option<&'a ReleaseFile> {
    let is_listed = view.tab == Tab::Versions && app.project_focus(view) == ProjectFocus::Body;
    if !is_listed {
        return None;
    }
    if app.pack.is_browsing() {
        let release = view.loaded()?.releases.get(view.version)?;

        Some(&release.dated.release)
    } else {
        view.release_to_use(&app.pack)
    }
}

pub(crate) fn project_hints(app: &App, view: &ProjectView, hints: &mut Hints) {
    if let Some(release) = listed_release(app, view) {
        let verb = match (app.pack.is_browsing(), view.entry_shown(&app.pack)) {
            (true, _) => "download",
            (false, Some(_)) => "use",
            (false, None) => "add",
        };
        let label = format!("{verb} {}", release.version_number);
        hints.word("enter", &label, KeyCode::Enter);
    }
    if app.pack.is_browsing() {
        hints.command(&QUIT, "quit");
    } else {
        hints.word("?", "keys", KeyCode::Char('?'));
    }
}

pub(crate) fn naming_hints(naming: &Naming, hints: &mut Hints) {
    hints.word("enter", "create", KeyCode::Enter);
    if !naming.suggestions().is_empty() {
        hints.word("tab", "complete", KeyCode::Tab);
    }
    hints.word("esc", "cancel", KeyCode::Esc);
}

pub(crate) fn save_as_hints(app: &App, page: &SaveAsPage, hints: &mut Hints) {
    let words = if page.left_behind.is_empty() {
        "save"
    } else {
        "save anyway"
    };
    hints.word("enter", words, KeyCode::Enter);
    hints.word("esc", "cancel", KeyCode::Esc);
    scroll_hint(app, hints);
}

fn page_hints(app: &App, hints: &mut Hints) {
    if app.ui.value_menu.is_some() {
        hints.enter_and_esc("choose", "close");
        return;
    }
    app.shown_page().footer_hints(app, hints);
}

pub(crate) fn scroll_hint(app: &App, hints: &mut Hints) {
    if app.ui.drawn.page_can_scroll {
        hints.word("↓", "scroll", KeyCode::Down);
    }
}

fn hints(app: &App) -> Vec<KeyHint> {
    let mut hints = Hints::default();

    if app.ui.asking_before_editing.is_some() {
        hints.word("y", "proceed", KeyCode::Char('y'));
        hints.word("n", "quit", KeyCode::Char('n'));
    } else if app.ui.asking_to_quit {
        hints.word("s", "save", KeyCode::Char('s'));
        hints.word("d", "don't save", KeyCode::Char('d'));
        hints.word("esc", "cancel", KeyCode::Esc);
    } else if app.tree.typing_filter {
        hints.word("enter", "keep", KeyCode::Enter);
        hints.word("esc", "clear", KeyCode::Esc);
    } else {
        page_hints(app, &mut hints);
    }
    if app.ui.icons() == IconSet::Plain {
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
    let icons = app.ui.icons();

    if let Some(question) = app.ui.asking_before_editing {
        return Some(Text::styled(format!(" {question}"), bold()));
    }
    if app.ui.asking_to_quit {
        return Some(Text::styled(" unsaved changes", bold()));
    }
    if app.shows_the_tree() && (app.tree.typing_filter || !app.tree.filter.value().is_empty()) {
        let sign = match icons {
            IconSet::Plain => "/",
            _ => icons.icon(Icon::Details),
        };

        return Some(Text::from(format!(" {sign} {}", app.tree.filter.value())));
    }
    if let Some(busy) = app.jobs.busy {
        let busy = icons.before(Icon::Busy, busy);

        return Some(Text::styled(format!(" {busy}"), app.ui.colors.dim));
    }

    app.ui.notice.as_ref().map(|notice| {
        let style: Style = if notice.is_problem {
            app.ui.colors.bad
        } else {
            bold()
        };

        Text::styled(format!(" {}", notice.text), style)
    })
}

pub fn rows(app: &App, width: u16) -> Vec<Vec<KeyHint>> {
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

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<Vec<KeyHint>>) {
    for (line, row) in rows.into_iter().enumerate() {
        let y = area.y + line as u16;
        if y >= area.bottom() {
            break;
        }
        let mut x = area.x;

        for hint in row {
            let width = hint.width() as u16;
            let place = Rect::new(x, y, width, 1).intersection(area);
            let hovered = app
                .ui
                .mouse
                .at
                .is_some_and(|pointer| place.contains(pointer));
            let under = if hovered {
                app.ui.colors.hover
            } else {
                Style::new()
            };
            app.ui.drawn.hits.add(place, ClickTarget::Key(hint.press));
            frame.render_widget(Line::from(hint.spans(app)).style(under), place);
            x += width;
        }
    }
}
