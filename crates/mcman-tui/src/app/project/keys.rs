use ratatui::crossterm::event::KeyCode;

use crate::app::{
    keys::{moved, scrolled},
    App, Page, ProjectView, Section,
};

impl App {
    pub(crate) fn on_project_key(&mut self, code: KeyCode) {
        let Some(view) = self.project() else {
            return;
        };
        let section = view.section;
        let is_browsing = self.is_browsing();

        match code {
            KeyCode::Left | KeyCode::Char('h') if section == Section::Gallery => {
                self.turn_gallery(-1);
            }
            KeyCode::Right | KeyCode::Char('l') if section == Section::Gallery => {
                self.turn_gallery(1);
            }
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => self.act_on_project_row(),
            KeyCode::Char('a') if section == Section::Overview && !is_browsing => {
                self.add_project(None);
            }
            KeyCode::Char('q') if is_browsing => self.quit(),
            KeyCode::Char('o') => self.open_first_link(),
            KeyCode::Char('?') if !is_browsing => self.open_page(Page::Help { scroll: 0 }),
            code if section == Section::Overview => self.move_in_overview(code),
            code => self.move_in_list(code),
        }
    }

    fn open_first_link(&mut self) {
        let page = self.project().and_then(ProjectView::loaded);
        if let Some(link) = page.and_then(|page| page.links.first()) {
            let url = link.url.clone();
            self.open_link(url);
        }
    }

    fn move_in_list(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        let Some(rows) = self.project().map(|view| self.rows_in_section(view)) else {
            return;
        };
        if let Some(view) = self.project_mut() {
            view.selected = moved(view.selected, code, rows, page_rows);
        }
    }

    fn move_in_overview(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        let Some(rows) = self.project().map(|view| self.rows_in_section(view)) else {
            return;
        };
        let Some(view) = self.project_mut() else {
            return;
        };
        let is_on_the_last_row = view.selected + 1 >= rows;

        match code {
            KeyCode::Up | KeyCode::Char('k') if view.scroll == 0 => {
                view.selected = view.selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') if !is_on_the_last_row => view.selected += 1,
            KeyCode::Home => (view.selected, view.scroll) = (0, 0),
            code => view.scroll = scrolled(view.scroll, code, page_rows),
        }
    }

    fn turn_gallery(&mut self, by: isize) {
        let Some(view) = self.project_mut() else {
            return;
        };
        let count = view.loaded().map_or(0, |page| page.gallery.len());
        if count > 0 {
            view.picture = (view.picture as isize + by).rem_euclid(count as isize) as usize;
        }
    }
}
