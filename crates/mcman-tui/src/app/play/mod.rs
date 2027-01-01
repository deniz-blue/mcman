use std::{future::Future, path::PathBuf, time::Duration};

use mcman_edit::{Entry, EntryId};
use mcman_mmc::{Launcher, LauncherPlaces, LAUNCHER_QUIET_LIMIT};
use mcman_ops::play::{ListedInstance, PlayTarget};
use mcman_resolve::context::AppContext;

use crate::{
    app::{commands::Screen, AfterSaving, App, Page},
    play_jobs::{listing, PlayedTarget},
    worker::message_with_a_reason_per_line,
};

mod behaviour;
mod chooser;
mod focus;
mod game;
mod keys;
mod picking;
mod poll;
mod pull;
mod session;

pub(crate) use chooser::{ChoiceRow, Chooser};
pub(crate) use focus::{PlayAction, PlayFocus};
pub(crate) use poll::Poll;
pub(crate) use session::{Game, PlaySession, Question};

#[derive(Clone)]
pub struct PlayOptions {
    pub target: PlayTarget,
    pub launchers: Vec<Launcher>,
    pub instances: Vec<ListedInstance>,
}

pub(crate) enum PlayView {
    Listing,
    Choosing(Box<Chooser>),
    Playing(Box<PlaySession>),
    Unavailable(String),
}

pub struct PlayPage {
    pub(crate) entry: EntryId,
    pub(crate) target: String,
    pub(crate) generation: u64,
    pub(crate) view: PlayView,
    pub(crate) scrolled_past_selection: u16,
}

impl PlayPage {
    fn played_target(&self, manifest: PathBuf) -> PlayedTarget {
        PlayedTarget {
            manifest,
            name: self.target.clone(),
        }
    }
}

pub(crate) struct LauncherSearch {
    pub(crate) places: LauncherPlaces,
    pub(crate) quiet_limit: Duration,
}

impl Default for LauncherSearch {
    fn default() -> Self {
        Self {
            places: LauncherPlaces::default(),
            quiet_limit: LAUNCHER_QUIET_LIMIT,
        }
    }
}

impl App {
    pub fn with_launcher_places(mut self, places: LauncherPlaces) -> Self {
        self.launcher_search.places = places;

        self
    }

    pub fn with_launcher_quiet_limit(mut self, limit: Duration) -> Self {
        self.launcher_search.quiet_limit = limit;

        self
    }

    pub(crate) fn play_page(&self) -> Option<&PlayPage> {
        self.pages.iter().rev().find_map(|page| match page {
            Page::Play(page) => Some(page.as_ref()),
            _ => None,
        })
    }

    pub(crate) fn play_page_mut(&mut self) -> Option<&mut PlayPage> {
        self.pages.iter_mut().rev().find_map(|page| match page {
            Page::Play(page) => Some(page.as_mut()),
            _ => None,
        })
    }

    pub(crate) fn play_target_entry(&self) -> Option<Entry> {
        self.pack.entry_by_id(&self.play_page()?.entry)
    }

    pub(crate) fn session(&self) -> Option<&PlaySession> {
        match &self.play_page()?.view {
            PlayView::Playing(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn session_mut(&mut self) -> Option<&mut PlaySession> {
        match &mut self.play_page_mut()?.view {
            PlayView::Playing(session) => Some(session),
            _ => None,
        }
    }

    fn ask_for_the_play_page<T, W>(
        &mut self,
        work: impl FnOnce(AppContext, PlayedTarget) -> W + Send + 'static,
        then: impl FnOnce(&mut App, Result<T, String>) + Send + 'static,
    ) where
        T: Send + 'static,
        W: Future<Output = miette::Result<T>> + 'static,
    {
        let manifest = self.pack.file_path().to_owned();
        let Some(page) = self.play_page() else {
            return;
        };
        let generation = page.generation;
        let played = page.played_target(manifest);
        self.jobs.ask_then(
            move |ctx| async move {
                let done = work(ctx, played).await;

                done.map_err(message_with_a_reason_per_line)
            },
            move |app, done| {
                if app.is_the_play_page(generation) {
                    then(app, done);
                }
            },
        );
    }

    fn is_the_play_page(&self, generation: u64) -> bool {
        self.play_page()
            .is_some_and(|page| page.generation == generation)
    }

    pub(super) fn list_the_instances(&mut self) {
        let places = self.launcher_search.places.clone();
        self.ask_for_the_play_page(
            move |ctx, played| async move { listing(&ctx, played, &places).await },
            App::listed_instances,
        );
    }

    pub(crate) fn open_play(&mut self, target: &Entry) {
        if self.jobs.busy.is_some() || self.saves_first(AfterSaving::Play(target.name.clone())) {
            return;
        }
        let generation = self.jobs.next_generation();
        self.open_page(Page::Play(Box::new(PlayPage {
            entry: target.id.clone(),
            target: target.name.clone(),
            generation,
            view: PlayView::Listing,
            scrolled_past_selection: 0,
        })));
        self.list_the_instances();
    }

    pub(crate) fn play(&mut self, screen: Screen) {
        if let Some(target) = self.target_of(screen).filter(Entry::is_a_client_target) {
            self.open_play(&target);
        }
    }
}
