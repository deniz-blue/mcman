use std::time::{Duration, Instant};

use ratatui::{
    crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};

use crate::{
    app::{keys::moved, AddFocus, App, Page, ProjectFocus, Tab},
    hits::ClickTarget,
};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const WHEEL_ROWS: isize = 3;

impl App {
    pub fn on_mouse(&mut self, event: MouseEvent, now: Instant) {
        let position = Position::new(event.column, event.row);
        self.pointer = Some(position);

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click(position, now),
            MouseEventKind::ScrollUp => self.wheel(-WHEEL_ROWS),
            MouseEventKind::ScrollDown => self.wheel(WHEEL_ROWS),
            _ => {}
        }
    }

    fn click(&mut self, position: Position, now: Instant) {
        let target = self.hits.at(position).map(|(_, target)| target.clone());
        if self.is_asking_a_question() && !matches!(target, Some(ClickTarget::Key(_))) {
            return;
        }
        if self.value_menu.is_some() {
            return self.click_on_the_value_menu(target.as_ref());
        }
        if self.has_a_popup_on_the_tree() && self.click_beside_the_popup(target.as_ref()) {
            return;
        }
        if !matches!(target, Some(ClickTarget::Key(_) | ClickTarget::Crumb(_))) {
            self.cross_to_the_side_clicked(position);
        }
        let Some(target) = target else {
            return;
        };
        let is_second = self.is_second_click(&target, now);

        match target {
            ClickTarget::Row(row) => {
                self.leave_the_panel();
                self.click_row(row, is_second);
            }
            ClickTarget::Fold(row) => {
                self.leave_the_panel();
                self.cursor = row;
                self.toggle_fold();
            }
            ClickTarget::Key(key) => self.on_key(key),
            ClickTarget::Crumb(go) => self.go(go),
            ClickTarget::Source(source) => {
                self.focus_add(AddFocus::Types);
                self.switch_source(source);
            }
            ClickTarget::Input => self.focus_add(AddFocus::Input),
            ClickTarget::Tab(tab) => self.show_tab(tab),
            ClickTarget::PageAction => {
                self.focus_project(ProjectFocus::Button);
                self.take_page_action();
            }
            ClickTarget::TurnPicture(by) => {
                self.focus_project(ProjectFocus::Body);
                self.turn_gallery(by);
            }
            ClickTarget::Item(index) => self.click_page_item(index, is_second),
            ClickTarget::MenuItem(index) => self.click_menu_item(index),
            ClickTarget::Popup => {}
            ClickTarget::Play(focus) => self.click_play_focus(&focus),
            ClickTarget::Choice(index) => self.click_choice(index),
            ClickTarget::Unfold(path) => self.click_unfold(path),
            ClickTarget::Link(url) => self.open_link(url),
            ClickTarget::QuickAdd(index) => {
                self.select(index);
                self.open_result(true);
            }
        }
    }

    fn click_on_the_value_menu(&mut self, target: Option<&ClickTarget>) {
        match target {
            Some(ClickTarget::MenuItem(index)) => {
                if let Some(menu) = &mut self.value_menu {
                    menu.selected = *index;
                }
                self.take_value();
            }
            Some(ClickTarget::Popup) => {}
            Some(ClickTarget::Key(key)) => self.on_key(*key),
            _ => self.value_menu = None,
        }
    }

    fn cross_to_the_side_clicked(&mut self, position: Position) {
        let Some((results, page)) = self.sides_of_the_search else {
            return;
        };
        match self.page() {
            Page::Add(_) if page.contains(position) => self.open_the_page_beside(),
            Page::Project(_) if results.contains(position) => self.back(),
            _ => {}
        }
    }

    fn wheel_beside_the_results(&mut self, by: isize) -> bool {
        let Some(((results, page), pointer)) = self.sides_of_the_search.zip(self.pointer) else {
            return false;
        };
        if page.contains(pointer) {
            self.wheel_project(by);
            return true;
        }
        if results.contains(pointer) && matches!(self.page(), Page::Project(_)) {
            self.back();
        }

        false
    }

    fn select(&mut self, index: usize) {
        if let Some(selected) = self.selected_mut() {
            *selected = index;
        }
    }

    fn click_beside_the_popup(&mut self, target: Option<&ClickTarget>) -> bool {
        let is_the_row_being_named =
            self.naming().is_some() && target == Some(&ClickTarget::Row(self.cursor));
        if is_the_row_being_named {
            return true;
        }
        let is_outside_the_popup = !matches!(
            target,
            Some(
                ClickTarget::MenuItem(_)
                    | ClickTarget::Popup
                    | ClickTarget::Key(_)
                    | ClickTarget::Crumb(_)
            )
        );
        if is_outside_the_popup {
            self.back();
        }

        is_outside_the_popup
    }

    fn is_second_click(&mut self, target: &ClickTarget, now: Instant) -> bool {
        let is_second = self.last_click.take().is_some_and(|(at, clicked)| {
            clicked == *target && now.duration_since(at) < DOUBLE_CLICK
        });
        if !is_second {
            self.last_click = Some((now, target.clone()));
        }

        is_second
    }

    fn click_page_item(&mut self, index: usize, is_second: bool) {
        if self.is_on_tree() {
            self.open_row();
            self.select(index);
            self.act_on_page_row();
        } else if self.entry_page().is_some() {
            self.select(index);
            self.act_on_page_row();
        } else if matches!(self.page(), Page::Project(_)) {
            self.focus_project(ProjectFocus::Body);
            self.select(index);
            if is_second {
                self.act_on_project_row();
            }
        } else {
            self.click_item(index);
        }
    }

    fn click_menu_item(&mut self, index: usize) {
        if self.naming().is_some() {
            self.create_suggested(index);
        } else if self.palette().is_some() {
            self.select(index);
            self.run_chosen_command();
        } else {
            self.select(index);
            self.add_chosen();
        }
    }

    fn click_item(&mut self, index: usize) {
        self.notice = None;
        self.focus_add(AddFocus::Results);
        self.select(index);
        self.choose_selected();
    }

    fn click_row(&mut self, row: usize, is_second: bool) {
        self.notice = None;
        self.cursor = row;

        if self.busy.is_some() {
            return;
        }
        if self.held.is_some() {
            return self.put_down();
        }
        if is_second {
            self.enter_row();
        }
    }

    fn is_pointing_beside_the_panel(&self) -> bool {
        let pointer = self.pointer.zip(self.panel_from);

        pointer.is_some_and(|(pointer, edge)| pointer.x < edge)
    }

    fn wheel(&mut self, by: isize) {
        if let Some(menu) = &mut self.value_menu {
            let last = menu.options.len().saturating_sub(1);
            menu.selected = menu.selected.saturating_add_signed(by.signum()).min(last);
            return;
        }
        if self.wheel_beside_the_results(by) {
            return;
        }
        if self.is_pointing_beside_the_panel() {
            self.leave_the_panel();
        } else if self.panel_from.is_some() && self.is_on_tree() {
            return;
        }
        let shifted = |scroll: u16| {
            u16::try_from(usize::from(scroll).saturating_add_signed(by)).unwrap_or(u16::MAX)
        };
        let count = match self.entry_page() {
            Some(_) => self.selectable_page_rows().len(),
            None => self.list_length(),
        };

        match self.page_mut() {
            None | Some(Page::Tree) => {
                self.scroll = self.scroll.max(1).saturating_add_signed(by);
                self.follows_cursor = false;
            }
            Some(Page::Details(details)) => details.scroll = shifted(details.scroll),
            Some(Page::Preview(preview)) => preview.scroll = shifted(preview.scroll),
            Some(Page::SaveAs(page)) => page.scroll = shifted(page.scroll),
            Some(Page::Help { scroll } | Page::Findings { scroll, .. }) => {
                *scroll = shifted(*scroll);
            }
            Some(Page::Diff { scroll, .. }) => *scroll = scroll.saturating_add_signed(by),
            Some(Page::Naming(_)) => {}
            Some(Page::Entry(page)) => {
                let last = count.saturating_sub(1);
                page.selected = page.selected.saturating_add_signed(by).min(last);
            }
            Some(Page::Project(_)) => self.wheel_project(by),
            Some(Page::Play(_)) => self.wheel_play(by.signum()),
            Some(Page::Add(add)) if !add.results.found.is_empty() => {
                add.focus = AddFocus::Results;
                let results = &mut add.results;
                results.selected = results
                    .selected
                    .saturating_add_signed(by)
                    .min(results.found.len() - 1);
            }
            _ => {
                let code = if by < 0 { KeyCode::Up } else { KeyCode::Down };
                if let Some(selected) = self.selected_mut() {
                    *selected = moved(*selected, code, count, 1);
                }
            }
        }
    }

    fn wheel_project(&mut self, by: isize) {
        let Some(view) = self.project_mut() else {
            return;
        };
        if view.tab == Tab::About {
            view.scroll = u16::try_from(usize::from(view.scroll).saturating_add_signed(by))
                .unwrap_or(u16::MAX);
            return;
        }
        let rows = view.count_in(view.tab);
        if let Some(row) = view.highlighted_mut() {
            *row = row.saturating_add_signed(by).min(rows.saturating_sub(1));
            view.focus = ProjectFocus::Body;
        }
    }
}
