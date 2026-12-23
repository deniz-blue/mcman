use std::time::{Duration, Instant};

use ratatui::{
    crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};

use crate::{
    app::{keys::moved, App, Page, Section},
    hits::Target,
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
        let Some((_, target)) = self.hits.at(position).cloned() else {
            return;
        };
        let is_second = self.last_click.take().is_some_and(|(at, clicked)| {
            clicked == target && now.duration_since(at) < DOUBLE_CLICK
        });
        if !is_second {
            self.last_click = Some((now, target.clone()));
        }

        match target {
            Target::Row(row) => self.click_row(row, is_second),
            Target::Fold(row) => {
                self.cursor = row;
                self.toggle_fold();
            }
            Target::Key(key) => self.on_key(key),
            Target::Crumb(go) => self.go(go),
            Target::Source(source) => self.switch_source(source),
            Target::Item(index) if self.addon_page().is_some() => {
                self.select(index);
                self.act_on_addon_row();
            }
            Target::Item(index) if self.project().is_some() => {
                let is_a_page_row = self
                    .project()
                    .is_some_and(|view| view.section == Section::Overview);
                self.select(index);
                if is_a_page_row || is_second {
                    self.act_on_project_row();
                }
            }
            Target::Item(index) => self.click_item(index),
            Target::Link(url) => self.open_link(url),
            Target::QuickAdd(index) => {
                self.select(index);
                self.open_result(true);
            }
        }
    }

    fn select(&mut self, index: usize) {
        if let Some(selected) = self.selected_mut() {
            *selected = index;
        }
    }

    fn click_item(&mut self, index: usize) {
        self.notice = None;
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
            self.activate();
        }
    }

    fn wheel(&mut self, by: isize) {
        let shifted = |scroll: u16| {
            u16::try_from(usize::from(scroll).saturating_add_signed(by)).unwrap_or(u16::MAX)
        };
        let count = match self.addon_page() {
            Some(_) => self.selectable_addon_rows().len(),
            None => self.list_length(),
        };

        match self.page_mut() {
            None | Some(Page::Tree) => {
                self.scroll = self.scroll.saturating_add_signed(by);
                self.follows_cursor = false;
            }
            Some(Page::Details(details)) => details.scroll = shifted(details.scroll),
            Some(Page::Preview(preview)) => preview.scroll = shifted(preview.scroll),
            Some(Page::Pack { scroll } | Page::Help { scroll }) => *scroll = shifted(*scroll),
            Some(Page::Diff { scroll, .. }) => *scroll = scroll.saturating_add_signed(by),
            Some(Page::Project(view)) if view.section == Section::Overview => {
                view.scroll = shifted(view.scroll);
            }
            Some(Page::Project(_)) => {
                let code = match by < 0 {
                    true => KeyCode::Up,
                    false => KeyCode::Down,
                };
                self.on_project_key(code);
            }
            _ => {
                let code = match by < 0 {
                    true => KeyCode::Up,
                    false => KeyCode::Down,
                };
                if let Some(selected) = self.selected_mut() {
                    *selected = moved(*selected, code, count, 1);
                }
            }
        }
    }
}
