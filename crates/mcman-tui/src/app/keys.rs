use mcman_ops::editing::link::Link;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input, InputRequest};

use crate::app::{
    commands::{opens_the_palette, UserCommand},
    settings::setting_rows,
    AddFocus, AfterSaving, App, Page, PlayView, SAVING,
};

fn is_chorded_letter(key: KeyEvent) -> bool {
    let chord = KeyModifiers::CONTROL | KeyModifiers::ALT;

    matches!(key.code, KeyCode::Char(_)) && key.modifiers.intersects(chord)
}

fn goes_back(code: KeyCode) -> bool {
    matches!(code, KeyCode::Esc | KeyCode::Backspace)
}

pub(crate) fn moved(selected: usize, code: KeyCode, count: usize, page: usize) -> usize {
    let last = count.saturating_sub(1);

    match code {
        KeyCode::Up | KeyCode::Char('k') => selected.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => (selected + 1).min(last),
        KeyCode::PageUp => selected.saturating_sub(page),
        KeyCode::PageDown => (selected + page).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => selected,
    }
}

pub(crate) fn scrolled(scroll: u16, code: KeyCode, page: usize) -> u16 {
    let page = u16::try_from(page).unwrap_or(u16::MAX);

    match code {
        KeyCode::Up | KeyCode::Char('k') => scroll.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => scroll.saturating_add(1),
        KeyCode::PageUp => scroll.saturating_sub(page),
        KeyCode::PageDown | KeyCode::Char(' ') => scroll.saturating_add(page),
        KeyCode::Home => 0,
        KeyCode::End => u16::MAX,
        _ => scroll,
    }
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
        if self.is_asking_a_question() {
            return self.on_question_key(key);
        }
        if self.typing_filter {
            return self.on_filter_key(key);
        }
        let is_typing =
            self.naming().is_some() || self.entry_page().is_some_and(|page| page.typing.is_some());
        if control && key.code == KeyCode::Char('s') && !is_typing {
            return self.save_from_anywhere();
        }
        let reads_its_own_chords = match self.value_menu {
            Some(_) => false,
            None => self.takes_text() || matches!(self.page(), Page::Tree),
        };
        if is_chorded_letter(key) && !reads_its_own_chords {
            return;
        }
        if self.value_menu.is_some() {
            return self.on_value_menu_key(key);
        }

        match self.page() {
            Page::Tree => self.on_tree_key(key),
            Page::Commands(_) => self.on_palette_key(key),
            Page::Add(_) => self.on_add_key(key),
            Page::Choose(_) => self.on_choose_key(key),
            Page::Confirm(_)
            | Page::Destination { .. }
            | Page::Settings { .. }
            | Page::Choice { .. } => self.on_list_key(key.code),
            Page::Details(_) | Page::Preview(_) | Page::Help { .. } | Page::Findings { .. } => {
                self.on_text_key(key.code);
            }
            Page::Diff { .. } => self.on_diff_key(key.code),
            Page::Project(_) => {
                self.notice = None;
                self.on_project_key(key.code);
            }
            Page::Entry(_) => {
                self.notice = None;
                self.on_entry_page_key(key);
            }
            Page::Pick(_) => self.on_pick_key(key),
            Page::AddMenu(_) => self.on_add_menu_key(key),
            Page::Naming(_) => self.on_naming_key(key),
            Page::SaveAs(_) => self.on_save_as_key(key),
            Page::Play(_) => self.on_play_key(key),
        }
    }

    pub(crate) fn is_asking_a_question(&self) -> bool {
        self.asking_before_editing.is_some() || self.asking_to_quit
    }

    fn on_question_key(&mut self, key: KeyEvent) {
        if self.asking_before_editing.is_some() {
            match key.code {
                KeyCode::Char('y') => self.asking_before_editing = None,
                KeyCode::Char('n') | KeyCode::Esc => self.quit(),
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
        if self.typing_filter {
            if edit(&mut self.filter) {
                self.cursor = self.first_entry_row();
            }
            return;
        }
        match self.page_mut() {
            Some(Page::Add(add)) => {
                if edit(&mut add.input) {
                    self.typed_into_add(false);
                }
            }
            Some(Page::Commands(palette)) => {
                if edit(&mut palette.input) {
                    palette.selected = 0;
                }
            }
            Some(Page::Entry(page)) => {
                if let Some(typing) = &mut page.typing {
                    edit(&mut typing.input);
                }
            }
            Some(Page::Naming(naming)) => {
                if edit(&mut naming.input) {
                    naming.moved_to = None;
                }
            }
            Some(Page::Pick(pick)) => {
                if pick.typed.as_mut().is_some_and(edit) {
                    pick.selected = 0;
                }
            }
            Some(Page::Play(page)) => {
                if let PlayView::Choosing(chooser) = &mut page.view {
                    if edit(&mut chooser.filter) {
                        chooser.select_the_first_match();
                    }
                }
            }
            Some(Page::SaveAs(page)) => {
                if edit(&mut page.input) {
                    page.problem = None;
                    page.left_behind.clear();
                }
            }
            _ => {}
        }
    }

    fn takes_text(&self) -> bool {
        match self.page() {
            Page::Add(_) | Page::Commands(_) | Page::Naming(_) | Page::SaveAs(_) => true,
            Page::Entry(page) => page.typing.is_some(),
            Page::Pick(pick) => pick.typed.is_some(),
            Page::Play(page) => matches!(page.view, PlayView::Choosing(_)),
            _ => false,
        }
    }

    pub(crate) fn ask_to_quit(&mut self) {
        if self.busy == Some(SAVING) {
            return;
        }
        if self.is_unsaved() && !self.asking_to_quit {
            self.asking_to_quit = true;
            self.typing_filter = false;
        } else {
            self.quit();
        }
    }

    pub(crate) fn save_from_anywhere(&mut self) {
        if matches!(self.page(), Page::Diff { .. }) {
            return self.confirm_save();
        }
        if self.is_browsing() {
            return;
        }
        self.value_menu = None;
        if self.is_unsaved() {
            self.back_to(0);
        }
        self.save(None);
    }

    fn on_tree_key(&mut self, key: KeyEvent) {
        self.notice = None;
        if opens_the_palette(key) {
            return self.open_palette();
        }
        let puts_down =
            matches!(key.code, KeyCode::Enter | KeyCode::Char('m')) && !is_chorded_letter(key);
        if puts_down && self.held.is_some() && self.busy.is_none() {
            return self.put_down();
        }
        if let Some(command) = UserCommand::on_key(key) {
            return command.run_if_allowed(self);
        }
        if self.busy.is_some() || is_chorded_letter(key) {
            return;
        }

        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::PageUp => self.step(-(self.page_rows as isize)),
            KeyCode::PageDown => self.step(self.page_rows as isize),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Right | KeyCode::Char('l') => self.open_or_enter(),
            KeyCode::Left | KeyCode::Char('h') => self.close_or_leave(),
            KeyCode::Esc | KeyCode::Backspace => self.cancel(),
            KeyCode::Enter if self.held.is_none() => self.enter_row(),
            _ => {}
        }
    }

    fn cancel(&mut self) {
        if self.held.take().is_none() && self.marks.is_empty() && !self.filter.value().is_empty() {
            self.clear_filter();
        }
        self.marks.clear();
    }

    pub(crate) fn clear_filter(&mut self) {
        let current = self.current().map(|entry| entry.id.clone());
        self.filter.reset();
        self.typing_filter = false;
        self.cursor = self.first_entry_row();
        if let Some(id) = current {
            self.reveal(&id);
        }
    }

    fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.typing_filter = false,
            KeyCode::Esc => self.clear_filter(),
            KeyCode::Backspace if self.filter.value().is_empty() => self.clear_filter(),
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            _ => self.type_into_focused_input(key),
        }
    }

    fn on_choose_key(&mut self, key: KeyEvent) {
        let page = self.page_rows / 2;
        let is_alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => self.open_result(is_alt),
            code if goes_back(code) => self.back(),
            code => {
                if let Some(results) = self.results_mut() {
                    results.selected = moved(results.selected, code, results.found.len(), page);
                }
            }
        }
    }

    fn on_list_key(&mut self, code: KeyCode) {
        match code {
            code if goes_back(code) => self.back(),
            KeyCode::Enter | KeyCode::Char(' ') => self.choose_selected(),
            KeyCode::Left | KeyCode::Char('h') => self.cycle_setting(-1),
            KeyCode::Right | KeyCode::Char('l') => self.cycle_setting(1),
            code => {
                let (count, page) = (self.list_length(), self.page_rows);
                if let Some(selected) = self.selected_mut() {
                    *selected = moved(*selected, code, count, page);
                }
            }
        }
    }

    pub(crate) fn selected_mut(&mut self) -> Option<&mut usize> {
        match self.page_mut()? {
            Page::Destination { selected, .. }
            | Page::Settings { selected }
            | Page::Choice { selected, .. } => Some(selected),
            Page::Commands(palette) => Some(&mut palette.selected),
            Page::Confirm(confirm) => Some(&mut confirm.selected),
            Page::Add(add) => Some(&mut add.results.selected),
            Page::Choose(choose) => Some(&mut choose.results.selected),
            Page::Project(view) => view.highlighted_mut(),
            Page::Entry(page) => Some(&mut page.selected),
            Page::AddMenu(menu) => Some(&mut menu.selected),
            Page::Pick(pick) => Some(&mut pick.selected),
            _ => None,
        }
    }

    pub(crate) fn list_length(&self) -> usize {
        match self.page() {
            Page::Destination { moving, .. } => self.destinations(moving.as_ref()).len(),
            Page::Settings { .. } => setting_rows().len(),
            Page::Choice { setting, .. } => self.offered_choices(*setting).len(),
            Page::Confirm(_) => self.confirm_rows().len(),
            Page::Add(add) => add.results.found.len(),
            Page::Choose(choose) => choose.results.found.len(),
            Page::Pick(pick) => pick.shown().len(),
            Page::AddMenu(menu) => menu.choices.len(),
            Page::Commands(palette) => palette.shown().len(),
            _ => 0,
        }
    }

    pub(crate) fn choose_selected(&mut self) {
        match self.page() {
            Page::Destination { .. } => self.set_destination(),
            Page::Settings { .. } => self.activate_setting(),
            Page::Choice { setting, selected } => {
                let (setting, selected) = (*setting, *selected);
                self.choose(setting, selected);
            }
            Page::Confirm(_) => self.activate_confirm_row(),
            Page::Add(_) | Page::Choose(_) => self.open_result(false),
            Page::Pick(_) => self.take_picked(),
            Page::AddMenu(_) => self.add_chosen(),
            Page::Commands(_) => self.run_chosen_command(),
            _ => {}
        }
    }

    fn on_text_key(&mut self, code: KeyCode) {
        let page = self.page_rows;

        match code {
            code if goes_back(code) => self.back(),
            KeyCode::Enter if matches!(self.page(), Page::Preview(_)) => self.edit_file(),
            KeyCode::Char('?') if matches!(self.page(), Page::Preview(_)) => {
                self.open_page(Page::Help { scroll: 0 });
            }
            code => match self.page_mut() {
                Some(Page::Help { scroll } | Page::Findings { scroll, .. }) => {
                    *scroll = scrolled(*scroll, code, page);
                }
                Some(Page::Details(details)) => {
                    details.scroll = scrolled(details.scroll, code, page);
                }
                Some(Page::Preview(preview)) => {
                    preview.scroll = scrolled(preview.scroll, code, page);
                }
                _ => {}
            },
        }
    }

    fn on_diff_key(&mut self, code: KeyCode) {
        let page = self.page_rows as isize;
        let by = match code {
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            KeyCode::PageUp => -page,
            KeyCode::PageDown | KeyCode::Char(' ') => page,
            KeyCode::Char('y') => return self.confirm_save(),
            KeyCode::Char('n') => return self.back(),
            code if goes_back(code) => return self.back(),
            _ => return,
        };
        if let Some(Page::Diff { scroll, .. }) = self.page_mut() {
            *scroll = scroll.saturating_add_signed(by);
        }
    }

    fn on_quit_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('d' | 'n') => self.quit(),
            KeyCode::Char('s' | 'w') if self.busy.is_none() => {
                self.asking_to_quit = false;
                self.back_to(0);
                self.save(Some(AfterSaving::Quit));
            }
            KeyCode::Esc | KeyCode::Backspace => self.asking_to_quit = false,
            _ => {}
        }
    }
}
