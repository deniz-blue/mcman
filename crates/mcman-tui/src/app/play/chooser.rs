use mcman_mmc::LauncherKind;
use mcman_ops::play::ListedInstance;
use tui_input::Input;

use crate::{
    app::{
        play::{PlayOptions, PlaySession, PlayView},
        App,
    },
    play_jobs::{create, pick},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceRow {
    New,
    Launcher(LauncherKind),
    Instance(usize),
    OtherVersions(usize),
}

impl ChoiceRow {
    pub fn is_selectable(self) -> bool {
        !matches!(self, Self::Launcher(_))
    }
}

pub(crate) struct Chooser {
    pub listing: PlayOptions,
    pub filter: Input,
    pub shows_others: bool,
    pub selected: usize,
    pub was_playing: Option<Box<PlaySession>>,
}

impl Chooser {
    pub fn new(listing: PlayOptions, was_playing: Option<Box<PlaySession>>) -> Self {
        Self {
            listing,
            filter: Input::default(),
            shows_others: false,
            selected: 0,
            was_playing,
        }
    }

    fn matches(&self, listed: &ListedInstance) -> bool {
        let wanted = self.filter.value().to_lowercase();

        listed.instance.name.to_lowercase().contains(&wanted)
    }

    fn is_offered_at_once(&self, listed: &ListedInstance) -> bool {
        listed.fits_target || listed.is_picked || !self.filter.value().is_empty()
    }

    pub fn rows(&self) -> Vec<ChoiceRow> {
        let found = || {
            self.listing
                .instances
                .iter()
                .enumerate()
                .filter(|(_, listed)| self.matches(listed))
        };
        let mut rows = vec![ChoiceRow::New];

        for launcher in &self.listing.launchers {
            let here: Vec<ChoiceRow> = found()
                .filter(|(_, listed)| listed.launcher.kind == launcher.kind)
                .filter(|(_, listed)| self.shows_others || self.is_offered_at_once(listed))
                .map(|(index, _)| ChoiceRow::Instance(index))
                .collect();
            if !here.is_empty() {
                rows.push(ChoiceRow::Launcher(launcher.kind));
                rows.extend(here);
            }
        }
        let others = found()
            .filter(|(_, listed)| !self.is_offered_at_once(listed))
            .count();
        if others > 0 {
            rows.push(ChoiceRow::OtherVersions(others));
        }

        rows
    }

    pub fn selectable(&self) -> Vec<ChoiceRow> {
        let mut rows = self.rows();
        rows.retain(|row| row.is_selectable());

        rows
    }

    pub fn current(&self) -> Option<ChoiceRow> {
        self.selectable().get(self.selected).copied()
    }

    pub fn select_the_first_match(&mut self) {
        let first_instance = self
            .selectable()
            .iter()
            .position(|row| matches!(row, ChoiceRow::Instance(_)));

        self.selected = if self.filter.value().is_empty() {
            0
        } else {
            first_instance.unwrap_or(0)
        };
    }
}

impl App {
    pub(super) fn listed_instances(&mut self, listing: Result<PlayOptions, String>) {
        let Some(page) = self.play_page_mut() else {
            return;
        };
        let listing = match listing {
            Ok(listing) => listing,
            Err(error) => {
                page.view = PlayView::Unavailable(error);
                return;
            }
        };
        match &mut page.view {
            PlayView::Choosing(chooser) => {
                chooser.listing = listing;
                let last = chooser.selectable().len().saturating_sub(1);
                chooser.selected = chooser.selected.min(last);
            }
            PlayView::Listing => {
                let picked = listing.instances.iter().find(|listed| listed.is_picked);
                page.view = match picked.cloned() {
                    Some(picked) => PlayView::Playing(Box::new(PlaySession::new(listing, picked))),
                    None => PlayView::Choosing(Box::new(Chooser::new(listing, None))),
                };
            }
            PlayView::Playing(_) | PlayView::Unavailable(_) => {}
        }
    }

    pub(crate) fn switch_instance(&mut self) {
        let Some(page) = self.play_page_mut() else {
            return;
        };
        let view = std::mem::replace(&mut page.view, PlayView::Listing);
        page.view = match view {
            PlayView::Playing(session) if !session.has_something_under_way() => {
                let listing = session.listing.clone();

                PlayView::Choosing(Box::new(Chooser::new(listing, Some(session))))
            }
            view => {
                page.view = view;
                return;
            }
        };
        self.list_the_instances();
    }

    pub(crate) fn keep_the_instance(&mut self) -> bool {
        let Some(page) = self.play_page_mut() else {
            return false;
        };
        let PlayView::Choosing(chooser) = &mut page.view else {
            return false;
        };
        let Some(mut session) = chooser.was_playing.take() else {
            return false;
        };
        session.forget_what_was_asked_for();
        page.view = PlayView::Playing(session);

        true
    }

    pub(crate) fn take_choice(&mut self) {
        let Some(page) = self.play_page_mut() else {
            return;
        };
        let PlayView::Choosing(chooser) = &mut page.view else {
            return;
        };
        match chooser.current() {
            Some(ChoiceRow::OtherVersions(_)) => chooser.shows_others = true,
            Some(ChoiceRow::Instance(index)) => {
                let listing = chooser.listing.clone();
                let listed = listing.instances[index].clone();
                let instance = listed.instance.clone();
                let kept = chooser
                    .was_playing
                    .take()
                    .filter(|session| session.played_in.instance.folder == instance.folder);
                let session = match kept {
                    Some(mut session) => {
                        session.forget_what_was_asked_for();
                        session
                    }
                    None => Box::new(PlaySession::new(listing, listed)),
                };
                page.view = PlayView::Playing(session);
                self.ask_for_the_play_page(
                    move |_, played| async move { pick(played, &instance).await },
                    App::picked,
                );
            }
            Some(ChoiceRow::New) => {
                let Some(launcher) = chooser.listing.launchers.first().cloned() else {
                    return;
                };
                let target = &chooser.listing.target;
                let new = target.new_instance(&target.project_name);
                page.view = PlayView::Listing;
                self.ask_for_the_play_page(
                    move |_, played| async move { create(played, &launcher, &new).await },
                    App::instance_created,
                );
            }
            Some(ChoiceRow::Launcher(_)) | None => {}
        }
    }

    fn picked(&mut self, picked: Result<(), String>) {
        if let Err(error) = picked {
            self.ui.complain(error);
        }
    }

    fn instance_created(&mut self, created: Result<(), String>) {
        match created {
            Ok(()) => self.list_the_instances(),
            Err(error) => {
                if let Some(page) = self.play_page_mut() {
                    page.view = PlayView::Unavailable(error);
                }
            }
        }
    }
}
