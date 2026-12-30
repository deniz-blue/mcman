use ratatui::crossterm::event::KeyCode;

use crate::app::{settings::setting_rows, App, Page, PlayView, ProjectView, Tab};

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
        if let Some(menu) = &mut self.value_menu {
            let (selected, length) = (&mut menu.selected, menu.options.len());
            return Some(Movable::List { selected, length });
        }
        let counted = match self.page() {
            Page::Tree => self.rows().len(),
            Page::Entry(_) => self
                .entry_on_page()
                .map_or(0, |entry| self.selectable_rows_of_page(&entry).len()),
            Page::Destination { moving, .. } => self.destinations(moving.as_ref()).len(),
            Page::Choice { setting, .. } => self.offered_choices(*setting).len(),
            Page::Confirm(_) => self.confirm_rows().len(),
            _ => 0,
        };
        let (selected, length) = match self.pages.last_mut() {
            None | Some(Page::Tree) => (&mut self.cursor, counted),
            Some(Page::Entry(page)) => (&mut page.selected, counted),
            Some(Page::Confirm(page)) => (&mut page.selected, counted),
            Some(Page::Destination { selected, .. } | Page::Choice { selected, .. }) => {
                (selected, counted)
            }
            Some(Page::Settings { selected }) => (selected, setting_rows().len()),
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
            Some(Page::Details(details)) => return Some(Movable::Text(&mut details.scroll)),
            Some(Page::Preview(preview)) => return Some(Movable::Text(&mut preview.scroll)),
            Some(Page::SaveAs(page)) => return Some(Movable::Text(&mut page.scroll)),
            Some(
                Page::Diff { scroll, .. } | Page::Help { scroll } | Page::Findings { scroll, .. },
            ) => return Some(Movable::Text(scroll)),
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
        if self.value_menu.is_none() {
            match (self.page(), movement) {
                (Page::Tree, Movement::Wheel(rows)) => {
                    self.scroll = self.scroll.max(1).saturating_add_signed(rows);
                    self.follows_cursor = false;
                    return;
                }
                (Page::Tree, _) => self.follows_cursor = true,
                (Page::Entry(page), Movement::Step(by)) => {
                    let page = page.clone();
                    return self.step_a_line_of_the_entry_page(&page, by);
                }
                (Page::Play(play), Movement::Step(by) | Movement::Wheel(by))
                    if matches!(play.view, PlayView::Playing(_)) =>
                {
                    return self.move_or_scroll_the_session(by);
                }
                _ => {}
            }
        }
        let per_page = match self.page() {
            Page::Add(_) | Page::Choose(_) => self.page_rows / 2,
            _ => self.page_rows,
        };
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
