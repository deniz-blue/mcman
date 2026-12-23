use std::time::{Duration, Instant};

use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};

use crate::{
    app::{settings::rows, App, Mode},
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
            Target::Source(source) => self.switch_source(source),
            Target::Found(index) => {
                if let Mode::Add(window) = &mut self.mode {
                    window.selected = index;
                    self.choose_found();
                }
            }
            Target::Side(choice) => {
                if let Mode::Side { selected, .. } = &mut self.mode {
                    *selected = choice;
                    self.set_side();
                }
            }
            Target::Value(setting, choice) => {
                if let Mode::Settings { selected } = &mut self.mode {
                    let row = rows().iter().position(|(of, which)| {
                        *of == setting && which.is_none_or(|which| which == choice)
                    });
                    *selected = row.unwrap_or(*selected);
                    self.choose(setting, choice);
                }
            }
            Target::Outside => self.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            Target::Window => {}
        }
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

        match &mut self.mode {
            Mode::Tree | Mode::Filter => {
                self.scroll = self.scroll.saturating_add_signed(by);
                self.follows_cursor = false;
            }
            Mode::Add(window) => {
                let last = window.found.len().saturating_sub(1);
                window.selected = window.selected.saturating_add_signed(by.signum()).min(last);
            }
            Mode::Details(details) => details.scroll = shifted(details.scroll),
            Mode::Preview(preview) => preview.scroll = shifted(preview.scroll),
            Mode::Help { scroll } => *scroll = shifted(*scroll),
            Mode::Diff { scroll, .. } => *scroll = scroll.saturating_add_signed(by),
            Mode::Side { selected, .. } => {
                let last = self.document.side_choices().len().saturating_sub(1);
                *selected = selected.saturating_add_signed(by.signum()).min(last);
            }
            Mode::Settings { selected } => {
                *selected = selected
                    .saturating_add_signed(by.signum())
                    .min(rows().len() - 1);
            }
            Mode::ConfirmQuit => {}
        }
    }
}
