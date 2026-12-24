use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::backend::crossterm::EventHandler;

use crate::app::{keys::moved, AddFocus, App, Page};

impl App {
    pub(crate) fn on_add_key(&mut self, key: KeyEvent) {
        let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(focus) = self.add_page_mut().map(|add| add.focused()) else {
            return;
        };

        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Tab if self.is_browsing() => self.cycle_source(1),
            KeyCode::BackTab if self.is_browsing() => self.cycle_source(-1),
            KeyCode::Char('t') if is_control => self.choose_destination(),
            _ => match focus {
                AddFocus::Types => self.on_type_row_key(key),
                AddFocus::Input => self.on_search_input_key(key),
                AddFocus::Results => self.on_result_key(key),
            },
        }
    }

    fn on_type_row_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Left => self.step_source(-1),
            KeyCode::Right => self.step_source(1),
            KeyCode::Down | KeyCode::Enter => self.focus_add(AddFocus::Input),
            _ => self.type_into_input(key),
        }
    }

    fn on_search_input_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up if self.is_browsing() => self.focus_add(AddFocus::Types),
            KeyCode::Down => self.focus_add(AddFocus::Results),
            KeyCode::PageUp | KeyCode::PageDown => {
                self.focus_add(AddFocus::Results);
                self.move_in_results(key.code);
            }
            KeyCode::Enter => self.enter_search(key),
            _ => self.type_into_input(key),
        }
    }

    fn on_result_key(&mut self, key: KeyEvent) {
        let selected = self.add_page_mut().map_or(0, |add| add.results.selected);

        match key.code {
            KeyCode::Up if selected == 0 => self.focus_add(AddFocus::Input),
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Home
            | KeyCode::End => self.move_in_results(key.code),
            KeyCode::Enter => self.open_result(key.modifiers.contains(KeyModifiers::ALT)),
            _ => self.type_into_input(key),
        }
    }

    fn enter_search(&mut self, key: KeyEvent) {
        if !self.open_typed_address() {
            self.open_result(key.modifiers.contains(KeyModifiers::ALT));
        }
    }

    fn move_in_results(&mut self, code: KeyCode) {
        let page = self.page_rows / 2;
        if let Some(add) = self.add_page_mut() {
            let results = &mut add.results;
            results.selected = moved(results.selected, code, results.found.len(), page);
        }
    }

    fn type_into_input(&mut self, key: KeyEvent) {
        let is_browsing = self.is_browsing();
        let is_typing = matches!(
            key.code,
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete
        );
        let Some(Page::Add(add)) = self.page_mut() else {
            return;
        };
        if key.code == KeyCode::Backspace && add.input.value().is_empty() {
            if !is_browsing {
                self.back();
            }
            return;
        }
        if is_typing {
            add.focus = AddFocus::Input;
        }
        let changed = add.input.handle_event(&Event::Key(key));
        if changed.is_some_and(|changed| changed.value) {
            self.typed_into_add(false);
        }
    }

    pub(crate) fn focus_add(&mut self, focus: AddFocus) {
        if let Some(add) = self.add_page_mut() {
            add.focus = focus;
        }
    }

    fn step_source(&mut self, by: isize) {
        let Some(add) = self.add_page_mut() else {
            return;
        };
        let wanted = add.source.saturating_add_signed(by);
        if wanted != add.source && wanted < add.sources.len() {
            self.switch_source(wanted);
        }
    }

    fn cycle_source(&mut self, by: isize) {
        let Some(add) = self.add_page_mut() else {
            return;
        };
        let count = add.sources.len() as isize;
        let wanted = (add.source as isize + by).rem_euclid(count) as usize;
        self.switch_source(wanted);
    }
}
