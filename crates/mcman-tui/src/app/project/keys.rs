use ratatui::crossterm::event::KeyCode;

use crate::app::{
    keys::{moved, scrolled},
    App, Page, ProjectFocus, ProjectView, Tab,
};

impl App {
    pub(crate) fn is_picking_a_version_in_the_panel(&self, view: &ProjectView) -> bool {
        view.picks_a_version && self.has_panel()
    }

    pub(crate) fn project_focus(&self, view: &ProjectView) -> ProjectFocus {
        if matches!(self.page(), Page::Add(_)) {
            return ProjectFocus::Elsewhere;
        }
        if self.is_picking_a_version_in_the_panel(view) {
            return ProjectFocus::Body;
        }
        let has_nothing_to_enter = match view.tab {
            Tab::About => true,
            Tab::Gallery => view.count_in(view.tab) < 2,
            Tab::Versions | Tab::Links => view.count_in(view.tab) == 0,
        };

        match view.focus {
            ProjectFocus::Button if self.page_action(view).is_none() => ProjectFocus::Tabs,
            ProjectFocus::Body if has_nothing_to_enter => ProjectFocus::Tabs,
            focus => focus,
        }
    }

    fn on_panel_version_key(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;

        match code {
            KeyCode::Esc
            | KeyCode::Backspace
            | KeyCode::Tab
            | KeyCode::Left
            | KeyCode::Char('h') => self.back(),
            KeyCode::Enter => self.act_on_project_row(),
            KeyCode::Char('o') => self.open_first_link(),
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            code => {
                let Some(view) = self.project_mut() else {
                    return;
                };
                let count = view.count_in(Tab::Versions);
                view.version = moved(view.version, code, count, page_rows);
            }
        }
    }

    pub(crate) fn on_project_key(&mut self, code: KeyCode) {
        let is_browsing = self.is_browsing();
        let is_in_the_panel = self
            .project()
            .is_some_and(|view| self.is_picking_a_version_in_the_panel(view));
        if is_in_the_panel {
            return self.on_panel_version_key(code);
        }

        match code {
            KeyCode::Esc | KeyCode::Backspace => self.back(),
            KeyCode::Tab => self.cycle_tab(1),
            KeyCode::BackTab => self.cycle_tab(-1),
            KeyCode::Char('a') if !is_browsing => self.add_project(None),
            KeyCode::Char('q') if is_browsing => self.quit(),
            KeyCode::Char('o') => self.open_first_link(),
            KeyCode::Char('?') if !is_browsing => self.open_page(Page::Help { scroll: 0 }),
            code => match self.project().map(|view| self.project_focus(view)) {
                Some(ProjectFocus::Button) => self.on_page_button_key(code),
                Some(ProjectFocus::Tabs) => self.on_tab_row_key(code),
                Some(ProjectFocus::Body) => self.on_tab_body_key(code),
                Some(ProjectFocus::Elsewhere) | None => {}
            },
        }
    }

    fn on_page_button_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.take_page_action(),
            KeyCode::Down | KeyCode::Char('j') => self.focus_project(ProjectFocus::Tabs),
            _ => {}
        }
    }

    fn on_tab_row_key(&mut self, code: KeyCode) {
        let Some(view) = self.project() else {
            return;
        };
        let is_scrolled = view.tab == Tab::About && view.scroll > 0;
        let is_about = view.tab == Tab::About;

        match code {
            KeyCode::Left | KeyCode::Char('h') => self.step_tab(-1),
            KeyCode::Right | KeyCode::Char('l') => self.step_tab(1),
            KeyCode::Up | KeyCode::Char('k') if !is_scrolled => {
                self.focus_project(ProjectFocus::Button);
            }
            code if is_about => self.scroll_about(code),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => {
                self.focus_project(ProjectFocus::Body);
            }
            _ => {}
        }
    }

    fn on_tab_body_key(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        let Some(view) = self.project_mut() else {
            return;
        };
        let rows = view.count_in(view.tab);
        let is_gallery = view.tab == Tab::Gallery;
        let row = view.highlighted_mut().map_or(0, |row| *row);

        match code {
            KeyCode::Up | KeyCode::Char('k') if row == 0 => view.focus = ProjectFocus::Tabs,
            KeyCode::Left | KeyCode::Char('h') if is_gallery => self.turn_gallery(-1),
            KeyCode::Right | KeyCode::Char('l') if is_gallery => self.turn_gallery(1),
            KeyCode::Enter => self.act_on_project_row(),
            code => {
                if let Some(row) = view.highlighted_mut() {
                    *row = moved(*row, code, rows, page_rows);
                }
            }
        }
    }

    pub(crate) fn focus_project(&mut self, focus: ProjectFocus) {
        if let Some(view) = self.project_mut() {
            view.focus = focus;
        }
    }

    pub(crate) fn show_tab(&mut self, tab: Tab) {
        if let Some(view) = self.project_mut() {
            view.tab = tab;
            view.focus = ProjectFocus::Tabs;
        }
    }

    fn tab_after(&self, by: isize, wraps: bool) -> Option<Tab> {
        let view = self.project()?;
        let tabs = view.tabs();
        let at = tabs.iter().position(|tab| *tab == view.tab)?;
        let count = tabs.len() as isize;
        let wanted = at as isize + by;
        let wanted = match wraps {
            true => wanted.rem_euclid(count),
            false => wanted.clamp(0, count - 1),
        };

        tabs.get(wanted as usize).copied()
    }

    fn step_tab(&mut self, by: isize) {
        if let Some(tab) = self.tab_after(by, false) {
            self.show_tab(tab);
        }
    }

    fn cycle_tab(&mut self, by: isize) {
        if let Some(tab) = self.tab_after(by, true) {
            self.show_tab(tab);
        }
    }

    fn scroll_about(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        if let Some(view) = self.project_mut() {
            view.scroll = scrolled(view.scroll, code, page_rows);
        }
    }

    fn open_first_link(&mut self) {
        let page = self.project().and_then(ProjectView::loaded);
        if let Some(link) = page.and_then(|page| page.links.first()) {
            let url = link.url.clone();
            self.open_link(url);
        }
    }

    pub(crate) fn turn_gallery(&mut self, by: isize) {
        let Some(view) = self.project_mut() else {
            return;
        };
        let count = view.count_in(Tab::Gallery);
        if count > 0 {
            view.picture = (view.picture as isize + by).rem_euclid(count as isize) as usize;
        }
    }
}
