use mcman_editing::link::Link;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input, InputRequest};

use crate::app::{
    commands::{opens_the_palette, UserCommand, COMMANDS},
    ui::Ui,
    AddFocus, AfterSaving, App, Page, SAVING,
};

fn is_chorded_letter(key: KeyEvent) -> bool {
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
            return self.on_filter_key(key);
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
        let is_a_web_link = Link::read(text).is_some_and(|link| !matches!(link, Link::Path(_)));
        if is_a_web_link {
            add.input = Input::default();
        }
        typed(&mut add.input, text);
        if !(is_a_web_link && self.open_typed_address()) {
            self.typed_into_add(is_a_web_link);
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
            if edit(&mut self.tree.filter) {
                self.tree.cursor = self.first_entry_row();
            }
            return;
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
        if self.ui.busy == Some(SAVING) {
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

    pub(crate) fn on_tree_key(&mut self, key: KeyEvent) {
        self.ui.notice = None;
        if opens_the_palette(key) {
            return self.open_palette();
        }
        let puts_down =
            matches!(key.code, KeyCode::Enter | KeyCode::Char('m')) && !is_chorded_letter(key);
        if puts_down && self.tree.held.is_some() && self.ui.busy.is_none() {
            return self.put_down();
        }
        if let Some(command) = UserCommand::on_key(COMMANDS, key) {
            return command.run_if_allowed(self);
        }
        if self.ui.busy.is_some() || is_chorded_letter(key) {
            return;
        }

        match key.code {
            KeyCode::Right | KeyCode::Char('l') => self.open_or_enter(),
            KeyCode::Left | KeyCode::Char('h') => self.close_or_leave(),
            KeyCode::Esc | KeyCode::Backspace => self.cancel(),
            KeyCode::Enter if self.tree.held.is_none() => self.enter_row(),
            code => self.move_by_key(code),
        }
    }

    fn cancel(&mut self) {
        if self.tree.held.take().is_none()
            && self.tree.marks.is_empty()
            && !self.tree.filter.value().is_empty()
        {
            self.clear_filter();
        }
        self.tree.marks.clear();
    }

    pub(crate) fn clear_filter(&mut self) {
        let current = self.current().map(|entry| entry.id.clone());
        self.tree.filter.reset();
        self.tree.typing_filter = false;
        self.tree.cursor = self.first_entry_row();
        if let Some(id) = current {
            self.reveal(&id);
        }
    }

    fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.tree.typing_filter = false,
            KeyCode::Esc => self.clear_filter(),
            KeyCode::Backspace if self.tree.filter.value().is_empty() => self.clear_filter(),
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            _ => self.type_into_focused_input(key),
        }
    }

    pub(crate) fn on_choose_key(&mut self, key: KeyEvent) {
        let is_alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => self.open_result(is_alt),
            code if goes_back(code) => self.back(),
            code => self.move_by_key(code),
        }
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
            KeyCode::Char('s' | 'w') if self.ui.busy.is_none() => {
                self.ui.asking_to_quit = false;
                self.back_to(0);
                self.save(Some(AfterSaving::Quit));
            }
            KeyCode::Esc | KeyCode::Backspace => self.ui.asking_to_quit = false,
            _ => {}
        }
    }
}

impl Ui {
    pub(crate) fn is_asking_a_question(&self) -> bool {
        self.asking_before_editing.is_some() || self.asking_to_quit
    }
}
