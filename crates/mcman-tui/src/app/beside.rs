use std::time::Instant;

use mcman_editing::project_page::{PageRequest, ProjectPage};

use crate::app::{
    panel::{NARROWEST_WITH_A_PANEL, SETTLES_AFTER},
    App, Page, ProjectView,
};

const MOST_PAGES_KEPT: usize = 16;

#[derive(Default)]
pub(crate) struct PagesBeside {
    pub shown: Option<Box<ProjectView>>,
    shown_since: Option<Instant>,
    kept: Vec<ProjectView>,
}

impl PagesBeside {
    fn keep(&mut self, view: ProjectView) {
        self.kept.retain(|kept| kept.request != view.request);
        self.kept.push(view);
        let too_many = self.kept.len().saturating_sub(MOST_PAGES_KEPT);
        self.kept.drain(..too_many);
    }

    fn put_away(&mut self) {
        if let Some(shown) = self.shown.take() {
            self.keep(*shown);
        }
    }

    fn take(&mut self, request: &PageRequest) -> Option<ProjectView> {
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.request == *request)
        {
            self.put_away();
        }
        let at = self.kept.iter().position(|kept| kept.request == *request)?;
        let view = self.kept.remove(at);
        let has_failed = matches!(view.page, Some(Err(_)));

        (!has_failed).then_some(view)
    }

    pub(crate) fn take_in(
        &mut self,
        request: &PageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        let shown = self.shown.iter_mut().map(Box::as_mut);
        for view in shown.chain(&mut self.kept) {
            view.take_in(request, page);
        }
    }
}

impl App {
    pub(crate) fn has_room_beside_the_results(&self) -> bool {
        let is_searching = match self.page() {
            Page::Add(_) => true,
            Page::Project(_) => self.add_page().is_some(),
            Page::Tree
            | Page::Details(_)
            | Page::Entry(_)
            | Page::AddMenu(_)
            | Page::Naming(_)
            | Page::Play(_)
            | Page::Pick(_)
            | Page::Preview(_)
            | Page::Choose(_)
            | Page::Confirm(_)
            | Page::Destination(_)
            | Page::Diff { .. }
            | Page::Help(_)
            | Page::Settings(_)
            | Page::SettingChoice(_)
            | Page::Commands(_)
            | Page::Findings(_)
            | Page::SaveAs(_) => false,
        };

        is_searching && self.ui.frame_columns >= NARROWEST_WITH_A_PANEL
    }

    pub(crate) fn columns_of_the_page(&self) -> u16 {
        if self.has_room_beside_the_results() {
            self.ui.frame_columns / 2
        } else {
            self.ui.frame_columns
        }
    }

    pub(crate) fn with_what_was_kept(&mut self, fresh: ProjectView) -> ProjectView {
        let kept = self
            .add_page_mut()
            .and_then(|add| add.beside.take(&fresh.request));

        match kept {
            Some(kept) => ProjectView {
                found: fresh.found,
                ..kept
            },
            None => fresh,
        }
    }

    pub(crate) fn keep_the_closed_page(&mut self, view: ProjectView) {
        if let Some(add) = self.add_page_mut() {
            add.beside.keep(view);
        }
    }

    pub(crate) fn follow_the_selected_result(&mut self, now: Instant) {
        if !self.has_room_beside_the_results() {
            return;
        }
        let Page::Add(add) = self.page() else {
            return;
        };
        let wanted = add
            .results
            .current()
            .and_then(|found| self.view_of_result(found));
        let is_shown = add.beside.shown.as_ref().map(|shown| &shown.request)
            == wanted.as_ref().map(|wanted| &wanted.request);

        if !is_shown {
            if let Some(add) = self.add_page_mut() {
                add.beside.put_away();
            }
            let wanted = wanted.map(|wanted| Box::new(self.with_what_was_kept(wanted)));
            if let Some(add) = self.add_page_mut() {
                add.beside.shown = wanted;
                add.beside.shown_since = Some(now);
            }
        }
        self.ask_for_the_page_once_it_rests(now);
    }

    fn ask_for_the_page_once_it_rests(&mut self, now: Instant) {
        let Some(add) = self.add_page_mut() else {
            return;
        };
        let has_rested = add
            .beside
            .shown_since
            .is_some_and(|since| now.duration_since(since) >= SETTLES_AFTER);
        let Some(mut shown) = add.beside.shown.take() else {
            return;
        };
        if has_rested && !shown.is_asked_for {
            if (self.pack.may_look_up_unasked)(shown.request.source.addon_kind()) {
                self.ui.ask_for_the_page(&mut shown);
            } else {
                shown.waits_to_be_opened = true;
            }
        }
        if let Some(add) = self.add_page_mut() {
            add.beside.shown = Some(shown);
        }
    }

    pub(crate) fn open_the_page_beside(&mut self) {
        let Some(add) = self.add_page_mut() else {
            return;
        };
        if let Some(mut shown) = add.beside.shown.take() {
            self.ui.ask_for_the_page(&mut shown);
            self.open_page(Page::Project(shown));
        }
    }
}
