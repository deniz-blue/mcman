use mcman_ops::editing::Link;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::app::{App, Mode, SAVING};

impl App {
    pub fn on_key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            return self.ask_to_quit();
        }

        match self.mode {
            Mode::Tree => self.on_tree_key(key, control),
            Mode::Filter => self.on_filter_key(key),
            Mode::Add(_) => self.on_add_key(key),
            Mode::Side { .. } => self.on_side_key(key.code),
            Mode::Details(_) => self.on_details_key(key.code),
            Mode::Preview(_) => self.on_preview_key(key.code),
            Mode::Diff { .. } => self.on_diff_key(key.code),
            Mode::Help { .. } => self.on_help_key(key.code),
            Mode::Settings { .. } => self.on_settings_key(key.code),
            Mode::ConfirmQuit => self.on_quit_key(key.code),
        }
    }

    pub fn on_paste(&mut self, text: &str) {
        let text = text.replace(['\r', '\n'], " ");
        let text = text.trim();

        match &mut self.mode {
            Mode::Add(window) => {
                if text.starts_with("http") && Link::read(text).is_some() {
                    window.input = Input::default();
                }
                for character in text.chars() {
                    window
                        .input
                        .handle(tui_input::InputRequest::InsertChar(character));
                }
                self.typed_into_add();
            }
            Mode::Filter => {
                for character in text.chars() {
                    self.filter
                        .handle(tui_input::InputRequest::InsertChar(character));
                }
                self.cursor = 0;
            }
            _ => {}
        }
    }

    fn ask_to_quit(&mut self) {
        if self.busy == Some(SAVING) {
            return;
        }
        match self.is_unsaved() && !matches!(self.mode, Mode::ConfirmQuit) {
            true => self.mode = Mode::ConfirmQuit,
            false => self.quit(),
        }
    }

    fn on_tree_key(&mut self, key: KeyEvent, control: bool) {
        self.notice = None;

        match key.code {
            KeyCode::Char('?') => self.mode = Mode::Help { scroll: 0 },
            KeyCode::Char(',') => self.mode = Mode::Settings { selected: 0 },
            _ if self.busy.is_some() && key.code != KeyCode::Char('q') => {}
            KeyCode::Char('z') if control => self.undo(),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::PageUp => self.step(-(self.page as isize)),
            KeyCode::PageDown => self.step(self.page as isize),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Right | KeyCode::Char('l') => self.open_or_enter(),
            KeyCode::Left | KeyCode::Char('h') => self.close_or_leave(),
            KeyCode::Enter | KeyCode::Char('m') if self.held.is_some() => self.put_down(),
            KeyCode::Esc => self.cancel(),
            KeyCode::Char('q') => self.ask_to_quit(),
            KeyCode::Char('/') => self.mode = Mode::Filter,
            _ if self.held.is_some() => {}
            KeyCode::Enter => self.activate(),
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Char('a') => self.start_adding(),
            KeyCode::Char('u') => self.update(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove(),
            KeyCode::Char('m') => self.pick_up(),
            KeyCode::Char('s') => self.pick_side(),
            KeyCode::Char('e') => self.edit_file(),
            KeyCode::Char('w') => self.save(),
            _ => {}
        }
    }

    fn cancel(&mut self) {
        if self.held.take().is_none() && self.marks.is_empty() && !self.filter.value().is_empty() {
            self.filter.reset();
            self.cursor = 0;
        }
        self.marks.clear();
    }

    fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.mode = Mode::Tree,
            KeyCode::Esc => {
                self.filter.reset();
                self.mode = Mode::Tree;
            }
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            _ => {
                self.filter.handle_event(&Event::Key(key));
                self.cursor = 0;
            }
        }
    }

    fn on_add_key(&mut self, key: KeyEvent) {
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        let (current, count) = (window.source, window.sources.len());
        let last = window.found.len().saturating_sub(1);
        let page = self.page / 2;

        match key.code {
            KeyCode::Esc => self.step_back_in_add(),
            KeyCode::Enter => self.choose_found(),
            KeyCode::Tab => self.switch_source(current + 1),
            KeyCode::BackTab => self.switch_source(current + count - 1),
            KeyCode::Up => window.selected = window.selected.saturating_sub(1),
            KeyCode::Down => window.selected = (window.selected + 1).min(last),
            KeyCode::PageUp => window.selected = window.selected.saturating_sub(page),
            KeyCode::PageDown => window.selected = (window.selected + page).min(last),
            _ => {
                let changed = window.input.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.typed_into_add();
                }
            }
        }
    }

    fn on_side_key(&mut self, code: KeyCode) {
        let choices = self.document.side_choices();
        let Mode::Side { selected, .. } = &mut self.mode else {
            return;
        };
        match code {
            KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                *selected = (*selected + 1).min(choices.len() - 1);
            }
            KeyCode::Enter => self.set_side(),
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Tree,
            _ => {}
        }
    }

    fn on_details_key(&mut self, code: KeyCode) {
        let Mode::Details(details) = &mut self.mode else {
            return;
        };
        match code {
            KeyCode::Up | KeyCode::Char('k') => details.scroll = details.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => details.scroll = details.scroll.saturating_add(1),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.mode = Mode::Tree,
            _ => {}
        }
    }

    fn on_preview_key(&mut self, code: KeyCode) {
        let page = u16::try_from(self.page).unwrap_or(u16::MAX);
        let Mode::Preview(preview) = &mut self.mode else {
            return;
        };
        let scroll = &mut preview.scroll;
        match code {
            KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
            KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
            KeyCode::PageDown | KeyCode::Char(' ') => *scroll = scroll.saturating_add(page),
            KeyCode::Char('e') => self.edit_file(),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.mode = Mode::Tree,
            _ => {}
        }
    }

    fn on_diff_key(&mut self, code: KeyCode) {
        let page = self.page as isize;
        let Mode::Diff { scroll, .. } = &mut self.mode else {
            return;
        };
        let by = match code {
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            KeyCode::PageUp => -page,
            KeyCode::PageDown | KeyCode::Char(' ') => page,
            KeyCode::Char('y') => return self.confirm_save(),
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('q') => {
                self.mode = Mode::Tree;
                return;
            }
            _ => return,
        };
        *scroll = scroll.saturating_add_signed(by);
    }

    fn on_help_key(&mut self, code: KeyCode) {
        let Mode::Help { scroll } = &mut self.mode else {
            return;
        };
        match code {
            KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
            _ => self.mode = Mode::Tree,
        }
    }

    fn on_quit_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y') => self.quit(),
            KeyCode::Char('w') => {
                self.mode = Mode::Tree;
                self.save();
            }
            KeyCode::Char('n') | KeyCode::Esc => self.mode = Mode::Tree,
            _ => {}
        }
    }
}
