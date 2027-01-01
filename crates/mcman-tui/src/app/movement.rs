use ratatui::crossterm::event::KeyCode;

use crate::app::{App, Page, PlayView, ProjectView, Tab};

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
        if let Some(menu) = &mut self.ui.value_menu {
            let (selected, length) = (&mut menu.selected, menu.options.len());
            return Some(Movable::List { selected, length });
        }
        let rows_of_the_entry = self
            .entry_on_page()
            .map_or(0, |entry| self.selectable_rows_of_page(&entry).len());
        let (selected, length) = match self.pages.last_mut() {
            None | Some(Page::Tree) => {
                let length = self.tree.rows(&self.pack).len();
                (&mut self.tree.cursor, length)
            }
            Some(Page::Entry(page)) => (&mut page.selected, rows_of_the_entry),
            Some(Page::Confirm(page)) => return Some(page.movable(&self.pack)),
            Some(Page::Destination(page)) => return Some(page.movable(&self.pack)),
            Some(Page::Settings(page)) => return Some(page.movable()),
            Some(Page::SettingChoice(page)) => return Some(page.movable(&self.ui)),
            Some(Page::Add(page)) => (&mut page.results.selected, page.results.found.len()),
            Some(Page::Choose(page)) => (&mut page.results.selected, page.results.found.len()),
            Some(Page::AddMenu(menu)) => (&mut menu.selected, menu.choices.len()),
            Some(Page::Commands(palette)) => {
                let length = palette.shown().len();
                (&mut palette.selected, length)
            }
            Some(Page::Pick(pick)) => {
                let length = pick.shown().len();
                (&mut pick.selected, length)
            }
            Some(Page::Play(play)) => match &mut play.view {
                PlayView::Choosing(chooser) => {
                    let length = chooser.selectable().len();
                    (&mut chooser.selected, length)
                }
                PlayView::Playing(_) => return None,
                PlayView::Listing | PlayView::Unavailable(_) => {
                    return Some(Movable::Text(&mut play.scrolled_past_selection));
                }
            },
            Some(Page::Project(view)) => return view.movable_part(),
            Some(Page::Details(page)) => return Some(Movable::Text(&mut page.scroll.row)),
            Some(Page::Preview(page)) => return Some(Movable::Text(&mut page.scroll.row)),
            Some(Page::SaveAs(page)) => return Some(Movable::Text(&mut page.scroll.row)),
            Some(Page::Help(page)) => return Some(Movable::Text(&mut page.scroll.row)),
            Some(Page::Findings(page)) => return Some(Movable::Text(&mut page.scroll.row)),
            Some(Page::Diff { scroll, .. }) => return Some(Movable::Text(scroll)),
            Some(Page::Naming(_)) => return None,
        };

        Some(Movable::List { selected, length })
    }

    pub(crate) fn select(&mut self, index: usize) {
        if let Some(Movable::List { selected, .. }) = self.movable_part() {
            *selected = index;
        }
    }

    pub(crate) fn move_on_screen(&mut self, movement: Movement) {
        if self.ui.value_menu.is_none() {
            match self.page() {
                Page::Tree => {
                    if let Movement::Wheel(rows) = movement {
                        self.tree.scroll = self.tree.scroll.max(1).saturating_add_signed(rows);
                        self.tree.follows_cursor = false;
                        return;
                    }
                    self.tree.follows_cursor = true;
                }
                Page::Entry(page) => {
                    if let Movement::Step(by) = movement {
                        let page = page.clone();
                        return self.step_a_line_of_the_entry_page(&page, by);
                    }
                }
                Page::Play(play) => {
                    if let (Movement::Step(by) | Movement::Wheel(by), PlayView::Playing(_)) =
                        (movement, &play.view)
                    {
                        return self.move_or_scroll_the_session(by);
                    }
                }
                Page::Details(_)
                | Page::AddMenu(_)
                | Page::Naming(_)
                | Page::Pick(_)
                | Page::Project(_)
                | Page::Preview(_)
                | Page::Add(_)
                | Page::Choose(_)
                | Page::Confirm(_)
                | Page::Destination(_)
                | Page::Diff { .. }
                | Page::Help(_)
                | Page::Settings(_)
                | Page::SettingChoice(_)
                | Page::Commands(_)
                | Page::Findings(_)
                | Page::SaveAs(_) => {}
            }
        }
        let per_page = self.page().rows_of_a_jump(self.ui.page_rows);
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
