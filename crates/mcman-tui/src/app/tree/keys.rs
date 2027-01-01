use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::backend::crossterm::EventHandler;

use super::TreePage;
use crate::{
    app::{
        commands::{Screen, UserCommand, COMMANDS, TREE_FOOTER_COMMANDS},
        keys::is_chorded_letter,
        pack::KnownPack,
        pages::{PageKeys, PageRequest},
        ui::Ui,
        App, CommandPalette,
    },
    view::footer::{command_hints, Hints},
};

#[derive(Clone, Copy)]
pub(crate) enum TreeKey {
    PutDown,
    Open,
    Close,
    Cancel,
    Enter,
    Move(KeyCode),
}

impl TreePage {
    pub(crate) fn press_while_filtering(&mut self, key: KeyEvent, pack: &KnownPack) {
        match key.code {
            KeyCode::Enter => self.typing_filter = false,
            KeyCode::Esc => self.clear_filter(pack),
            KeyCode::Backspace if self.filter.value().is_empty() => self.clear_filter(pack),
            KeyCode::Up => self.step(pack, -1),
            KeyCode::Down => self.step(pack, 1),
            _ => self.edit_the_filter(pack, |filter| {
                let changed = filter.handle_event(&Event::Key(key));

                changed.is_some_and(|changed| changed.value)
            }),
        }
    }
}

impl PageKeys for TreePage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        ui.notice = None;
        if CommandPalette::is_opened_by(key) {
            return Some(PageRequest::OpenCommandPalette);
        }
        let puts_down =
            matches!(key.code, KeyCode::Enter | KeyCode::Char('m')) && !is_chorded_letter(key);
        if puts_down && self.held.is_some() {
            return Some(PageRequest::OnTheTree(TreeKey::PutDown));
        }
        if let Some(command) = UserCommand::on_key(COMMANDS, key) {
            return Some(PageRequest::Run(command));
        }
        if is_chorded_letter(key) {
            return Some(PageRequest::Nothing);
        }
        let pressed = match key.code {
            KeyCode::Right | KeyCode::Char('l') => TreeKey::Open,
            KeyCode::Left | KeyCode::Char('h') => TreeKey::Close,
            KeyCode::Esc | KeyCode::Backspace => TreeKey::Cancel,
            KeyCode::Enter => TreeKey::Enter,
            code => TreeKey::Move(code),
        };

        Some(PageRequest::OnTheTree(pressed))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        if self.held.is_some() {
            return hints.enter_and_esc("put down", "cancel");
        }
        if let Some(entry) = self.current(&app.pack) {
            let folds = app.pack.can_fold(entry);
            let is_the_pack = app.pack.is_the_pack(&entry.id);
            let enter = match (folds, self.is_open(entry)) {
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
}
