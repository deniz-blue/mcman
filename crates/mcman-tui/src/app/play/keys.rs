use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::app::{
    play::{ChoiceRow, Chooser, PlayFocus, PlaySession, PlayView},
    App, HelpPage, Page,
};

fn unfold(session: &mut PlaySession, open: bool) -> bool {
    let Some(focus) = session.selected() else {
        return false;
    };
    let change = session.listed_changes().iter().find(|change| match &focus {
        PlayFocus::Change(path) => change.path == *path,
        PlayFocus::File(file) => change.files.contains(file),
        _ => false,
    });
    let Some(path) = change
        .filter(|change| change.can_be_taken_file_by_file())
        .map(|change| change.path.clone())
    else {
        return false;
    };
    if open {
        session.unfolded.insert(path)
    } else {
        session.cursor = Some(PlayFocus::Change(path.clone()));
        session.unfolded.remove(&path)
    };

    true
}

impl App {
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
        let Some(session) = self.session_mut() else {
            return;
        };
        if !session.unfolded.remove(&path) {
            session.unfolded.insert(path);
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
                if !unfold(session, true) {
                    session.move_across(1);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if !unfold(session, false) {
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
