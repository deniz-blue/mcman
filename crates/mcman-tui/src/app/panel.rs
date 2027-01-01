use std::time::{Duration, Instant};

use mcman_edit::{Entry, EntryId};

use crate::app::{tree::TreePage, ui::Ui, App, Page};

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
        Page::AddMenu(_) | Page::Naming(_) | Page::Commands(_) => depth == 0,
        Page::Pick(_) => depth > 0,
        Page::Destination(page) => depth > 0 && page.moving.is_some(),
        Page::Entry(_) | Page::Play(_) => true,
        Page::Project(view) => depth > 0 && view.picks_a_version,
        Page::Tree
        | Page::Details(_)
        | Page::Preview(_)
        | Page::Add(_)
        | Page::Choose(_)
        | Page::Confirm(_)
        | Page::Diff { .. }
        | Page::Help(_)
        | Page::Settings(_)
        | Page::SettingChoice(_)
        | Page::Findings(_)
        | Page::SaveAs(_) => false,
    }
}

impl App {
    pub(crate) fn has_panel(&self) -> bool {
        let mut pages = self.pages.iter().enumerate();

        self.ui.frame_columns >= NARROWEST_WITH_A_PANEL
            && !self.pack.is_browsing()
            && pages.all(|(depth, page)| fits_in_the_panel(depth, page))
    }

    pub(crate) fn shows_the_tree(&self) -> bool {
        self.is_on_tree() || self.has_panel() || self.has_a_popup_on_the_tree()
    }

    pub(crate) fn has_a_popup_on_the_tree(&self) -> bool {
        self.add_menu().is_some() || self.naming().is_some() || self.palette().is_some()
    }

    fn id_in_panel(&self) -> Option<&EntryId> {
        let opened = self.pages.iter().rev().find_map(|page| match page {
            Page::Entry(page) => Some(&page.id),
            Page::Play(page) => Some(&page.entry),
            Page::Tree
            | Page::Details(_)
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
            | Page::SaveAs(_) => None,
        });

        opened.or_else(|| self.current().map(|entry| &entry.id))
    }

    pub(crate) fn entry_in_panel(&self) -> Option<Entry> {
        self.pack.entry_by_id(self.id_in_panel()?)
    }

    pub(super) fn watch_the_cursor(&mut self, now: Instant) {
        let on = self.id_in_panel().cloned();
        if self.tree.cursor_rest.on != on || self.tree.cursor_rest.since.is_none() {
            self.tree.cursor_rest = CursorRest {
                on,
                since: Some(now),
                has_settled: false,
            };
        }
        let since = self.tree.cursor_rest.since.unwrap_or(now);
        self.tree.cursor_rest.has_settled = now.duration_since(since) >= SETTLES_AFTER;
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

impl Ui {
    pub(crate) fn panel_columns(&self) -> u16 {
        self.frame_columns / 3
    }
}

impl TreePage {
    pub(crate) fn has_cursor_settled(&self) -> bool {
        self.cursor_rest.has_settled
    }
}
