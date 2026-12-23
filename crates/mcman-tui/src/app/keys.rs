use mcman_ops::editing::Link;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input, InputRequest};

use crate::app::{App, Page, SAVING};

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
        if self.asking_to_quit {
            return self.on_quit_key(key.code);
        }
        if self.typing_filter {
            return self.on_filter_key(key);
        }

        match self.page() {
            Page::Tree => self.on_tree_key(key, control),
            Page::Add(_) => self.on_add_key(key),
            Page::Choose(_) => self.on_choose_key(key),
            Page::Confirm(_)
            | Page::Destination { .. }
            | Page::Side(_)
            | Page::Settings { .. }
            | Page::Choice { .. } => self.on_list_key(key.code),
            Page::Pack { .. } | Page::Details(_) | Page::Preview(_) | Page::Help { .. } => {
                self.on_text_key(key.code);
            }
            Page::Diff { .. } => self.on_diff_key(key.code),
            Page::Project(_) => {
                self.notice = None;
                self.on_project_key(key.code);
            }
            Page::Addon(_) => {
                self.notice = None;
                self.on_addon_key(key);
            }
        }
    }

    pub fn on_paste(&mut self, text: &str) {
        let text = text.replace(['\r', '\n'], " ");
        let text = text.trim();

        if self.typing_filter {
            typed(&mut self.filter, text);
            self.cursor = self.first_entry_row();
            return;
        }
        if let Some(typing) = self.addon_page_mut().and_then(|page| page.typing.as_mut()) {
            return typed(&mut typing.input, text);
        }
        let Some(Page::Add(add)) = self.page_mut() else {
            return;
        };
        let is_a_web_link = Link::read(text).is_some_and(|link| !matches!(link, Link::Path(_)));
        if is_a_web_link {
            add.input = Input::default();
        }
        typed(&mut add.input, text);
        if !(is_a_web_link && self.open_typed_address()) {
            self.typed_into_add(is_a_web_link);
        }
    }

    pub(crate) fn ask_to_quit(&mut self) {
        if self.busy == Some(SAVING) {
            return;
        }
        match self.is_unsaved() && !self.asking_to_quit {
            true => {
                self.asking_to_quit = true;
                self.typing_filter = false;
            }
            false => self.quit(),
        }
    }

    fn on_tree_key(&mut self, key: KeyEvent, control: bool) {
        self.notice = None;

        match key.code {
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            KeyCode::Char(',') => self.open_page(Page::Settings { selected: 0 }),
            _ if self.busy.is_some() && key.code != KeyCode::Char('q') => {}
            KeyCode::Char('z') if control => self.undo(),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::PageUp => self.step(-(self.page_rows as isize)),
            KeyCode::PageDown => self.step(self.page_rows as isize),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Right | KeyCode::Char('l') => self.open_or_enter(),
            KeyCode::Left | KeyCode::Char('h') => self.close_or_leave(),
            KeyCode::Enter | KeyCode::Char('m') if self.held.is_some() => self.put_down(),
            KeyCode::Esc | KeyCode::Backspace => self.cancel(),
            KeyCode::Char('q') => self.ask_to_quit(),
            KeyCode::Char('/') => self.typing_filter = true,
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
            self.clear_filter();
        }
        self.marks.clear();
    }

    fn clear_filter(&mut self) {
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
            _ => {
                let changed = self.filter.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.cursor = self.first_entry_row();
                }
            }
        }
    }

    fn on_add_key(&mut self, key: KeyEvent) {
        let page = self.page_rows / 2;
        let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
        let is_alt = key.modifiers.contains(KeyModifiers::ALT);
        let is_browsing = self.is_browsing();
        if key.code == KeyCode::Enter && self.open_typed_address() {
            return;
        }
        let Some(Page::Add(add)) = self.page_mut() else {
            return;
        };
        let (current, count) = (add.source, add.sources.len());

        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Backspace if add.input.value().is_empty() && !is_browsing => self.back(),
            KeyCode::Enter => self.open_result(is_alt),
            KeyCode::Tab => self.switch_source(current + 1),
            KeyCode::BackTab => self.switch_source(current + count - 1),
            KeyCode::Char('t') if is_control => self.choose_destination(),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                let results = &mut add.results;
                results.selected = moved(results.selected, key.code, results.found.len(), page);
            }
            _ => {
                let changed = add.input.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.typed_into_add(false);
                }
            }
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
            Page::Side(side) => Some(&mut side.selected),
            Page::Confirm(confirm) => Some(&mut confirm.selected),
            Page::Add(add) => Some(&mut add.results.selected),
            Page::Choose(choose) => Some(&mut choose.results.selected),
            Page::Project(view) => Some(&mut view.selected),
            Page::Addon(page) => Some(&mut page.selected),
            _ => None,
        }
    }

    pub(crate) fn list_length(&self) -> usize {
        match self.page() {
            Page::Destination { .. } => self.destinations().len(),
            Page::Settings { .. } => self.setting_rows().len(),
            Page::Choice { setting, .. } => self.offered_choices(*setting).len(),
            Page::Side(_) => self.document.side_choices().len(),
            Page::Confirm(_) => self.confirm_rows().len(),
            Page::Add(add) => add.results.found.len(),
            Page::Choose(choose) => choose.results.found.len(),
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
            Page::Side(_) => self.set_side(),
            Page::Confirm(_) => self.activate_confirm_row(),
            Page::Add(_) | Page::Choose(_) => self.open_result(false),
            _ => {}
        }
    }

    fn on_text_key(&mut self, code: KeyCode) {
        let page = self.page_rows;

        match code {
            code if goes_back(code) => self.back(),
            KeyCode::Char('e') if matches!(self.page(), Page::Preview(_)) => self.edit_file(),
            KeyCode::Char('?') if matches!(self.page(), Page::Preview(_)) => {
                self.open_page(Page::Help { scroll: 0 });
            }
            code => match self.page_mut() {
                Some(Page::Pack { scroll } | Page::Help { scroll }) => {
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
            KeyCode::Char('y') => self.quit(),
            KeyCode::Char('w') => {
                self.asking_to_quit = false;
                self.back_to(0);
                self.save();
            }
            KeyCode::Char('n') | KeyCode::Esc | KeyCode::Backspace => self.asking_to_quit = false,
            _ => {}
        }
    }
}
