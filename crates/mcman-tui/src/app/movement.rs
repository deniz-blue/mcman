use ratatui::crossterm::event::KeyCode;

use crate::app::{pages::PageBehaviour, App, ProjectView, Tab};

pub(crate) enum MenuKey {
    Leave,
    Choose,
}

impl MenuKey {
    pub(crate) fn of(code: KeyCode) -> Option<Self> {
        match code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => {
                Some(Self::Leave)
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l' | ' ') => Some(Self::Choose),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Movement {
    Step(isize),
    Page(isize),
    ToStart,
    ToEnd,
    Wheel(isize),
}

impl Movement {
    pub(crate) fn of(code: KeyCode) -> Option<Self> {
        match code {
            KeyCode::Up | KeyCode::Char('k') => Some(Self::Step(-1)),
            KeyCode::Down | KeyCode::Char('j') => Some(Self::Step(1)),
            KeyCode::PageUp => Some(Self::Page(-1)),
            KeyCode::PageDown => Some(Self::Page(1)),
            KeyCode::Home => Some(Self::ToStart),
            KeyCode::End => Some(Self::ToEnd),
            _ => None,
        }
    }

    fn target(self, from: usize, per_page: usize) -> usize {
        match self {
            Self::Step(rows) | Self::Wheel(rows) => from.saturating_add_signed(rows),
            Self::Page(pages) => {
                from.saturating_add_signed(pages.saturating_mul(per_page as isize))
            }
            Self::ToStart => 0,
            Self::ToEnd => usize::MAX,
        }
    }

    pub(crate) fn in_list(self, selected: usize, length: usize, per_page: usize) -> usize {
        self.target(selected, per_page)
            .min(length.saturating_sub(1))
    }
}

pub(crate) enum Movable<'a> {
    List {
        selected: &'a mut usize,
        length: usize,
    },
    Text(&'a mut u16),
}

impl Movable<'_> {
    pub(crate) fn move_by(self, movement: Movement, per_page: usize) {
        match self {
            Self::List { selected, length } => {
                *selected = movement.in_list(*selected, length, per_page);
            }
            Self::Text(scroll) => {
                let target = movement.target(usize::from(*scroll), per_page);
                *scroll = u16::try_from(target).unwrap_or(u16::MAX);
            }
        }
    }
}

impl ProjectView {
    pub(crate) fn movable_part(&mut self) -> Option<Movable<'_>> {
        if self.tab == Tab::About {
            return Some(Movable::Text(&mut self.scroll));
        }
        let length = self.count_in(self.tab);
        let selected = self.highlighted_mut()?;

        Some(Movable::List { selected, length })
    }
}

impl App {
    fn movable_part(&mut self) -> Option<Movable<'_>> {
        if self.ui.value_menu.is_some() {
            return self.ui.value_menu.as_mut().map(|menu| Movable::List {
                length: menu.options.len(),
                selected: &mut menu.selected,
            });
        }
        let page: &mut dyn PageBehaviour = match self.pages.last_mut() {
            Some(page) => page.behaviour_mut(),
            None => &mut self.tree,
        };

        page.movable(&self.pack, &self.ui)
    }

    pub(crate) fn select(&mut self, index: usize) {
        if let Some(Movable::List { selected, .. }) = self.movable_part() {
            *selected = index;
        }
    }

    pub(crate) fn move_on_screen(&mut self, movement: Movement) {
        if self.ui.value_menu.is_none() {
            let shown = self.shown_page_mut();
            if let Some(request) = shown.page.move_its_own_way(movement) {
                return self.carry_out(request);
            }
        }
        let per_page = self.shown_page().rows_of_a_jump(self.ui.drawn.page_rows);
        if let Some(movable) = self.movable_part() {
            movable.move_by(movement, per_page);
        }
    }

    pub(crate) fn move_by_key(&mut self, code: KeyCode) {
        let movement = match code {
            KeyCode::Char(' ') if matches!(self.movable_part(), Some(Movable::Text(_))) => {
                Some(Movement::Page(1))
            }
            code => Movement::of(code),
        };
        if let Some(movement) = movement {
            self.move_on_screen(movement);
        }
    }
}
