use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::backend::crossterm::EventHandler;

use mcman_ops::play::own_files::OwnFilesAnswer;

use crate::{
    app::{
        pack::KnownPack,
        pages::{PageKeys, PageRequest},
        play::{ChoiceRow, Chooser, PlayAction, PlayFocus, PlaySession, PlayView},
        ui::Ui,
        App, HelpPage, Page, PlayPage,
    },
    view::footer::{play_hints, Hints},
};

impl PageKeys for PlayPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        ui.notice = None;
        match &mut self.view {
            PlayView::Choosing(chooser) => chooser.press(key),
            PlayView::Playing(session) => session.press(key),
            PlayView::Listing | PlayView::Unavailable(_) => {
                matches!(key.code, KeyCode::Esc | KeyCode::Backspace).then_some(PageRequest::Back)
            }
        }
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        play_hints(app, hints);
        hints.back();
    }
}

impl Chooser {
    fn press(&mut self, key: KeyEvent) -> Option<PageRequest> {
        let is_unfiltered = self.filter.value().is_empty();
        match key.code {
            KeyCode::Esc if !is_unfiltered => {
                self.filter.reset();
                self.select_the_first_match();
            }
            KeyCode::Esc => return Some(PageRequest::LeaveTheChooser),
            KeyCode::Backspace if is_unfiltered => return Some(PageRequest::LeaveTheChooser),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => return None,
            KeyCode::Enter => return Some(PageRequest::TakeTheChooserRow),
            KeyCode::Right if matches!(self.current(), Some(ChoiceRow::OtherVersions(_))) => {
                self.shows_others = true;
            }
            _ => {
                let changed = self.filter.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.select_the_first_match();
                }
            }
        }

        Some(PageRequest::Nothing)
    }
}

impl PlaySession {
    fn press(&mut self, key: KeyEvent) -> Option<PageRequest> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => return Some(PageRequest::Back),
            KeyCode::Char('?') => {
                let help = Page::Help(Box::new(HelpPage::default()));

                return Some(PageRequest::Open(help));
            }
            KeyCode::Char('K') => return Some(PageRequest::KillTheGame),
            KeyCode::Enter => return Some(PageRequest::ActivatePlayFocus),
            KeyCode::Up | KeyCode::Down | KeyCode::Char('k' | 'j') => return None,
            KeyCode::Right | KeyCode::Char('l') => {
                if !self.unfold(true) {
                    self.move_across(1);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if !self.unfold(false) {
                    self.move_across(-1);
                }
            }
            KeyCode::Char(' ') => match self.selected() {
                Some(focus @ (PlayFocus::Change(_) | PlayFocus::File(_))) => {
                    self.cursor = Some(focus.clone());
                    self.toggle(&focus);
                }
                _ => return Some(PageRequest::ActivatePlayFocus),
            },
            _ => {}
        }

        Some(PageRequest::Nothing)
    }
}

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

    pub(crate) fn leave_the_chooser(&mut self) {
        if !self.keep_the_instance() {
            self.back();
        }
    }
}
