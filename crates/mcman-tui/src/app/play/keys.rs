use ratatui::crossterm::event::{KeyCode, KeyEvent};

use mcman_ops::play::own_files::OwnFilesAnswer;

use crate::app::{
    play::{ChoiceRow, Chooser, PlayAction, PlayFocus, PlaySession, PlayView},
    App, HelpPage, Page,
};

impl App {
    pub(crate) fn activate_play_focus(&mut self) {
        let Some(focus) = self.session().and_then(PlaySession::selected) else {
            return;
        };
        match focus {
            PlayFocus::Instance => self.switch_instance(),
            PlayFocus::Change(_) | PlayFocus::File(_) => self.pull_the_picked(),
            PlayFocus::Backup => self.open_the_backup(),
            PlayFocus::Action(action) => self.take_play_action(action),
        }
    }

    fn take_play_action(&mut self, action: PlayAction) {
        match action {
            PlayAction::Launch => self.launch(),
            PlayAction::Kill => self.kill_the_game(),
            PlayAction::Restart => self.restart_the_game(),
            PlayAction::OpenFolder => self.open_the_game_folder(),
            PlayAction::Keep => self.answer_about_own_files(OwnFilesAnswer::Keep),
            PlayAction::Replace => self.answer_about_own_files(OwnFilesAnswer::Replace),
            PlayAction::Pull => self.pull_the_picked(),
            PlayAction::PlayAnyway => self.play_over_the_changes(),
        }
    }

    fn open_the_game_folder(&mut self) {
        let folder = self
            .session()
            .map(|session| session.played_in.instance.game_folder());
        self.ui.open_folder(folder);
    }

    fn open_the_backup(&mut self) {
        let folder = self.session().and_then(|session| session.backup.clone());
        self.ui.open_folder(folder);
    }

    pub(crate) fn on_play_key(&mut self, key: KeyEvent) {
        self.ui.notice = None;
        match self.play_page().map(|page| &page.view) {
            Some(PlayView::Choosing(_)) => self.on_choosing_key(key),
            Some(PlayView::Playing(_)) => self.on_playing_key(key),
            _ => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.back(),
                code => self.move_by_key(code),
            },
        }
    }

    pub(crate) fn click_play_focus(&mut self, focus: &PlayFocus) {
        self.ui.notice = None;
        let Some(session) = self.session_mut() else {
            return;
        };
        session.cursor = Some(focus.clone());
        match focus {
            PlayFocus::Change(_) | PlayFocus::File(_) => session.toggle(focus),
            PlayFocus::Instance | PlayFocus::Action(_) | PlayFocus::Backup => {
                self.activate_play_focus();
            }
        }
    }

    pub(crate) fn click_choice(&mut self, index: usize) {
        self.ui.notice = None;
        if let Some(chooser) = self.chooser_mut() {
            chooser.selected = index;
            self.take_choice();
        }
    }

    pub(crate) fn click_unfold(&mut self, path: String) {
        if let Some(session) = self.session_mut() {
            session.toggle_unfolded(path);
        }
    }

    pub(crate) fn move_or_scroll_the_session(&mut self, by: isize) {
        let Some(page) = self.play_page_mut() else {
            return;
        };
        let PlayView::Playing(session) = &mut page.view else {
            return;
        };
        if by < 0 && page.scrolled_past_selection > 0 {
            page.scrolled_past_selection -= 1;
            return;
        }
        let before = session.selected();
        session.move_down(by);
        if by > 0 && session.selected() == before {
            page.scrolled_past_selection = page.scrolled_past_selection.saturating_add(1);
        }
    }

    pub(crate) fn chooser_mut(&mut self) -> Option<&mut Chooser> {
        match &mut self.play_page_mut()?.view {
            PlayView::Choosing(chooser) => Some(chooser),
            _ => None,
        }
    }

    fn on_choosing_key(&mut self, key: KeyEvent) {
        let Some(chooser) = self.chooser_mut() else {
            return;
        };
        match key.code {
            KeyCode::Esc if !chooser.filter.value().is_empty() => {
                chooser.filter.reset();
                chooser.select_the_first_match();
            }
            KeyCode::Esc => self.leave_the_chooser(),
            KeyCode::Backspace if chooser.filter.value().is_empty() => self.leave_the_chooser(),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                self.move_by_key(key.code);
            }
            KeyCode::Enter => self.take_choice(),
            KeyCode::Right if matches!(chooser.current(), Some(ChoiceRow::OtherVersions(_))) => {
                chooser.shows_others = true;
            }
            _ => self.type_into_focused_input(key),
        }
    }

    fn leave_the_chooser(&mut self) {
        if !self.keep_the_instance() {
            self.back();
        }
    }

    fn on_playing_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => return self.back(),
            KeyCode::Char('?') => return self.open_page(Page::Help(Box::new(HelpPage::default()))),
            KeyCode::Char('K') => return self.kill_the_game(),
            KeyCode::Enter => return self.activate_play_focus(),
            KeyCode::Up | KeyCode::Down | KeyCode::Char('k' | 'j') => {
                return self.move_by_key(key.code);
            }
            _ => {}
        }
        let Some(session) = self.session_mut() else {
            return;
        };
        match key.code {
            KeyCode::Right | KeyCode::Char('l') => {
                if !session.unfold(true) {
                    session.move_across(1);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if !session.unfold(false) {
                    session.move_across(-1);
                }
            }
            KeyCode::Char(' ') => match session.selected() {
                Some(focus @ (PlayFocus::Change(_) | PlayFocus::File(_))) => {
                    session.cursor = Some(focus.clone());
                    session.toggle(&focus);
                }
                _ => self.activate_play_focus(),
            },
            _ => {}
        }
    }
}
