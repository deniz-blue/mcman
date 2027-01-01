use mcman_model::addons::AddonSource;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input, InputRequest};

use crate::app::{AddFocus, AfterSaving, App, Page, SAVING};

pub(crate) fn is_chorded_letter(key: KeyEvent) -> bool {
    let chord = KeyModifiers::CONTROL | KeyModifiers::ALT;

    matches!(key.code, KeyCode::Char(_)) && key.modifiers.intersects(chord)
}

fn goes_back(code: KeyCode) -> bool {
    matches!(code, KeyCode::Esc | KeyCode::Backspace)
}

fn typed(input: &mut Input, text: &str) {
    for character in text.chars() {
        input.handle(InputRequest::InsertChar(character));
    }
}

impl App {
    pub fn on_key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            return self.ask_to_quit();
        }
        if self.ui.is_asking_a_question() {
            return self.on_question_key(key);
        }
        if self.tree.typing_filter {
            return self.tree.press_while_filtering(key, &self.pack);
        }
        let is_typing =
            self.naming().is_some() || self.entry_page().is_some_and(|page| page.typing.is_some());
        if control && key.code == KeyCode::Char('s') && !is_typing {
            return self.save_from_anywhere();
        }
        let reads_its_own_chords = self.ui.value_menu.is_none()
            && (self.is_on_tree() || self.shown_page_mut().page.text_input().is_some());
        if is_chorded_letter(key) && !reads_its_own_chords {
            return;
        }
        if self.ui.value_menu.is_some() {
            return self.on_value_menu_key(key);
        }
        self.press_on_the_page(key);
    }

    fn on_question_key(&mut self, key: KeyEvent) {
        if self.ui.asking_before_editing.is_some() {
            match key.code {
                KeyCode::Char('y') => self.ui.asking_before_editing = None,
                KeyCode::Char('n') | KeyCode::Esc => self.ui.quit(),
                _ => {}
            }
        } else if !is_chorded_letter(key) {
            self.on_quit_key(key.code);
        }
    }

    pub fn on_paste(&mut self, text: &str) {
        let text = text.replace(['\r', '\n'], " ");
        let text = text.trim();

        let Some(Page::Add(add)) = self.page_mut() else {
            return self.edit_focused_input(|input| {
                typed(input, text);
                !text.is_empty()
            });
        };
        add.focus = AddFocus::Input;
        let names_an_addon = text.parse::<AddonSource>().is_ok();
        if names_an_addon {
            add.input = Input::default();
        }
        typed(&mut add.input, text);
        if !(names_an_addon && self.open_typed_address()) {
            self.typed_into_add(names_an_addon);
        }
    }

    pub(crate) fn type_into_focused_input(&mut self, key: KeyEvent) {
        self.edit_focused_input(|input| {
            input
                .handle_event(&Event::Key(key))
                .is_some_and(|changed| changed.value)
        });
    }

    fn edit_focused_input(&mut self, edit: impl FnOnce(&mut Input) -> bool) {
        if self.tree.typing_filter {
            return self.tree.edit_the_filter(&self.pack, edit);
        }
        let page = self.shown_page_mut().page;
        if !page.text_input().is_some_and(edit) {
            return;
        }
        if let Some(request) = page.text_edited() {
            self.carry_out(request);
        }
    }

    pub(crate) fn ask_to_quit(&mut self) {
        if self.jobs.busy == Some(SAVING) {
            return;
        }
        if self.is_unsaved() && !self.ui.asking_to_quit {
            self.ui.asking_to_quit = true;
            self.tree.typing_filter = false;
        } else {
            self.ui.quit();
        }
    }

    pub(crate) fn save_from_anywhere(&mut self) {
        if matches!(self.page(), Some(Page::Diff(_))) {
            return self.confirm_save();
        }
        if self.pack.is_browsing() {
            return;
        }
        self.ui.value_menu = None;
        if self.is_unsaved() {
            self.back_to(0);
        }
        self.save(None);
    }

    pub(crate) fn choose_selected(&mut self) {
        let shown = self.shown_page_mut();
        if let Some(request) = shown.page.choose_selected_row(shown.pack, shown.ui) {
            self.carry_out(request);
        }
    }

    pub(crate) fn on_diff_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y') => self.confirm_save(),
            KeyCode::Char('n') => self.back(),
            code if goes_back(code) => self.back(),
            KeyCode::Home | KeyCode::End => {}
            code => self.move_by_key(code),
        }
    }

    fn on_quit_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('d' | 'n') => self.ui.quit(),
            KeyCode::Char('s' | 'w') if self.jobs.busy.is_none() => {
                self.ui.asking_to_quit = false;
                self.back_to(0);
                self.save(Some(AfterSaving::Quit));
            }
            KeyCode::Esc | KeyCode::Backspace => self.ui.asking_to_quit = false,
            _ => {}
        }
    }
}
