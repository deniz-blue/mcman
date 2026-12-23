use ratatui::crossterm::event::KeyCode;

use crate::app::{
    keys::{moved, scrolled},
    App, Page, ProjectView, Tab,
};

impl App {
    pub(crate) fn on_project_key(&mut self, code: KeyCode) {
        let Some(view) = self.project() else {
            return;
        };
        let (tab, is_enlarged) = (view.tab, view.is_enlarged);

        match code {
            KeyCode::Esc | KeyCode::Backspace if is_enlarged => self.act_on_tab(),
            KeyCode::Esc | KeyCode::Backspace => self.back(),
            KeyCode::Tab => self.switch_tab(1),
            KeyCode::BackTab => self.switch_tab(-1),
            KeyCode::Left | KeyCode::Char('h') if tab == Tab::Gallery => self.turn_gallery(-1),
            KeyCode::Right | KeyCode::Char('l') if tab == Tab::Gallery => self.turn_gallery(1),
            KeyCode::Left | KeyCode::Char('h') => self.switch_tab(-1),
            KeyCode::Right | KeyCode::Char('l') => self.switch_tab(1),
            KeyCode::Enter => self.act_on_tab(),
            KeyCode::Char('a') => self.add_project(None),
            KeyCode::Char('u') => self.update_project(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_project(),
            KeyCode::Char('v') => self.show_versions(),
            KeyCode::Char('s') => self.pick_side_of_project(),
            KeyCode::Char('o') => self.open_first_link(),
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            code => self.move_in_tab(code),
        }
    }

    fn show_versions(&mut self) {
        let has_versions = self
            .project()
            .is_some_and(|view| self.tabs(view).contains(&Tab::Versions));
        if has_versions {
            self.show_tab(Tab::Versions);
        }
    }

    fn pick_side_of_project(&mut self) {
        let entry = self.project().and_then(|view| self.entry_shown(view));
        let with_a_side = entry.filter(|entry| entry.actions.set_side);

        self.pick_side_of(with_a_side.into_iter().collect());
    }

    fn open_first_link(&mut self) {
        let page = self.project().and_then(ProjectView::loaded);
        if let Some(link) = page.and_then(|page| page.links.first()) {
            let url = link.url.clone();
            self.open_link(url);
        }
    }

    fn move_in_tab(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        let Some(rows) = self.project().map(|view| self.rows_in_tab(view)) else {
            return;
        };
        let Some(view) = self.project_mut() else {
            return;
        };
        match view.tab {
            Tab::Versions | Tab::Needs | Tab::Links => {
                view.selected = moved(view.selected, code, rows, page_rows);
            }
            Tab::About => view.scroll = scrolled(view.scroll, code, page_rows),
            Tab::Gallery => {}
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
