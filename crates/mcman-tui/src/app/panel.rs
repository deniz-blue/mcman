use std::time::{Duration, Instant};

use mcman_edit::{Entry, EntryId};

use crate::app::{App, Page};

pub(crate) const NARROWEST_WITH_A_PANEL: u16 = 110;
pub(crate) const SETTLES_AFTER: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(crate) struct CursorRest {
    on: Option<EntryId>,
    since: Option<Instant>,
    has_settled: bool,
}

fn fits_in_the_panel(depth: usize, page: &Page) -> bool {
    match page {
        Page::Entry(_) => true,
        Page::AddMenu(_) | Page::Naming(_) | Page::Commands(_) => depth == 0,
        Page::Pick(_) => depth > 0,
        Page::Destination { moving, .. } => depth > 0 && moving.is_some(),
        Page::Play(_) => true,
        Page::Project(view) => depth > 0 && view.picks_a_version,
        _ => false,
    }
}

impl App {
    pub(crate) fn has_panel(&self) -> bool {
        let mut pages = self.pages.iter().enumerate();

        self.frame_columns >= NARROWEST_WITH_A_PANEL
            && !self.is_browsing()
            && pages.all(|(depth, page)| fits_in_the_panel(depth, page))
    }

    pub(crate) fn shows_the_tree(&self) -> bool {
        self.is_on_tree() || self.has_panel() || self.has_a_popup_on_the_tree()
    }

    pub(crate) fn has_a_popup_on_the_tree(&self) -> bool {
        self.add_menu().is_some() || self.naming().is_some() || self.palette().is_some()
    }

    pub(crate) fn panel_columns(&self) -> u16 {
        self.frame_columns / 3
    }

    fn id_in_panel(&self) -> Option<&EntryId> {
        let opened = self.pages.iter().rev().find_map(|page| match page {
            Page::Entry(page) => Some(&page.id),
            Page::Play(page) => Some(&page.entry),
            _ => None,
        });

        opened.or_else(|| self.current().map(|entry| &entry.id))
    }

    pub(crate) fn entry_in_panel(&self) -> Option<Entry> {
        self.entry_by_id(self.id_in_panel()?)
    }

    pub(crate) fn has_cursor_settled(&self) -> bool {
        self.cursor_rest.has_settled
    }

    pub(super) fn watch_the_cursor(&mut self, now: Instant) {
        let on = self.id_in_panel().cloned();
        if self.cursor_rest.on != on || self.cursor_rest.since.is_none() {
            self.cursor_rest = CursorRest {
                on,
                since: Some(now),
                has_settled: false,
            };
        }
        let since = self.cursor_rest.since.unwrap_or(now);
        self.cursor_rest.has_settled = now.duration_since(since) >= SETTLES_AFTER;
    }

    pub(super) fn leave_the_panel(&mut self) {
        if self.has_panel() && !self.is_on_tree() && !self.has_a_popup_on_the_tree() {
            self.back_to(0);
        }
    }

    pub(super) fn keep_the_panel_entry_in_the_tree(&mut self) {
        if !self.has_panel() {
            return;
        }
        if let Some(Page::Entry(page)) = self.pages.first() {
            let id = page.id.clone();
            self.reveal(&id);
        }
    }
}
