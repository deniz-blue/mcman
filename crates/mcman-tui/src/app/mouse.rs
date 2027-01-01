use std::time::{Duration, Instant};

use ratatui::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};

use crate::{
    app::{AddFocus, App, Movement, Page, ProjectFocus, Tab},
    hits::ClickTarget,
};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
pub(crate) const WHEEL_ROWS: isize = 3;

impl App {
    pub fn on_mouse(&mut self, event: MouseEvent, now: Instant) {
        let position = Position::new(event.column, event.row);
        self.ui.mouse.at = Some(position);

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click(position, now),
            MouseEventKind::ScrollUp => self.wheel(-1),
            MouseEventKind::ScrollDown => self.wheel(1),
            _ => {}
        }
    }

    fn click(&mut self, position: Position, now: Instant) {
        let target = self
            .ui
            .drawn
            .hits
            .at(position)
            .map(|(_, target)| target.clone());
        if self.ui.is_asking_a_question() && !matches!(target, Some(ClickTarget::Key(_))) {
            return;
        }
        if self.ui.value_menu.is_some() {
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
        let is_second = self.ui.mouse.is_second_click(&target, now);

        match target {
            ClickTarget::Row(row) => {
                self.leave_the_panel();
                self.click_row(row, is_second);
            }
            ClickTarget::Fold(row) => {
                self.leave_the_panel();
                self.tree.cursor = row;
                self.toggle_fold();
            }
            ClickTarget::Key(key) => self.on_key(key),
            ClickTarget::Crumb(go) => self.go(go),
            ClickTarget::Source(source) => {
                self.focus_add(AddFocus::Types);
                if let Some(Page::Add(add)) = self.page_mut() {
                    add.switch_source(source);
                }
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
            ClickTarget::Link(url) => self.ui.open_link(url),
            ClickTarget::QuickAdd(index) => {
                self.select(index);
                self.open_result(true);
            }
        }
    }

    fn click_on_the_value_menu(&mut self, target: Option<&ClickTarget>) {
        match target {
            Some(ClickTarget::MenuItem(index)) => {
                if let Some(menu) = &mut self.ui.value_menu {
                    menu.selected = *index;
                }
                self.take_value();
            }
            Some(ClickTarget::Popup) => {}
            Some(ClickTarget::Key(key)) => self.on_key(*key),
            _ => self.ui.value_menu = None,
        }
    }

    fn cross_to_the_side_clicked(&mut self, position: Position) {
        let Some((results, page)) = self.ui.drawn.sides_of_the_search else {
            return;
        };
        if matches!(self.page(), Some(Page::Add(_))) && page.contains(position) {
            self.open_the_page_beside();
        } else if matches!(self.page(), Some(Page::Project(_))) && results.contains(position) {
            self.back();
        }
    }

    fn wheel_beside_the_results(&mut self, direction: isize) -> bool {
        let Some(((results, page), pointer)) =
            self.ui.drawn.sides_of_the_search.zip(self.ui.mouse.at)
        else {
            return false;
        };
        if page.contains(pointer) {
            self.wheel_project(direction * WHEEL_ROWS);
            return true;
        }
        if results.contains(pointer) && matches!(self.page(), Some(Page::Project(_))) {
            self.back();
        }

        false
    }

    fn click_beside_the_popup(&mut self, target: Option<&ClickTarget>) -> bool {
        let is_the_row_being_named =
            self.naming().is_some() && target == Some(&ClickTarget::Row(self.tree.cursor));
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

    fn click_page_item(&mut self, index: usize, is_second: bool) {
        if self.is_on_tree() {
            self.open_row();
        }
        if let Some(entry) = self.entry_on_page() {
            self.select(index);
            self.act_on_page_row(&entry, index);
        } else if matches!(self.page(), Some(Page::Project(_))) {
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
        self.ui.notice = None;
        self.focus_add(AddFocus::Results);
        self.select(index);
        self.choose_selected();
    }

    fn click_row(&mut self, row: usize, is_second: bool) {
        self.ui.notice = None;
        self.tree.cursor = row;

        if self.jobs.busy.is_some() {
            return;
        }
        if self.tree.held.is_some() {
            return self.put_down();
        }
        if is_second {
            self.enter_row();
        }
    }

    fn wheel(&mut self, direction: isize) {
        if self.ui.value_menu.is_some() {
            return self.move_on_screen(Movement::Wheel(direction));
        }
        if self.wheel_beside_the_results(direction) {
            return;
        }
        if self.ui.mouse.is_left_of(self.ui.drawn.panel_from) {
            self.leave_the_panel();
        } else if self.ui.drawn.panel_from.is_some() && self.is_on_tree() {
            return;
        }
        let rows = direction * self.shown_page().rows_per_notch();
        if matches!(self.page(), Some(Page::Project(_))) {
            return self.wheel_project(rows);
        }
        if let Some(Page::Add(add)) = self.page_mut() {
            if !add.results.found.is_empty() {
                add.focus = AddFocus::Results;
            }
        }
        self.move_on_screen(Movement::Wheel(rows));
    }

    fn wheel_project(&mut self, rows: isize) {
        let per_page = self.ui.drawn.page_rows;
        let Some(view) = self.project_mut() else {
            return;
        };
        if view.tab != Tab::About && view.highlighted_mut().is_some() {
            view.focus = ProjectFocus::Body;
        }
        if let Some(movable) = view.movable_part() {
            movable.move_by(Movement::Wheel(rows), per_page);
        }
    }
}

#[derive(Default)]
pub(crate) struct Mouse {
    pub at: Option<Position>,
    last_click: Option<(Instant, ClickTarget)>,
}

impl Mouse {
    fn is_second_click(&mut self, target: &ClickTarget, now: Instant) -> bool {
        let is_second = self.last_click.take().is_some_and(|(at, clicked)| {
            clicked == *target && now.duration_since(at) < DOUBLE_CLICK
        });
        if !is_second {
            self.last_click = Some((now, target.clone()));
        }

        is_second
    }

    fn is_left_of(&self, edge: Option<u16>) -> bool {
        let pointer = self.at.zip(edge);

        pointer.is_some_and(|(pointer, edge)| pointer.x < edge)
    }
}
