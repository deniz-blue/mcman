use std::time::Duration;

use mcman_edit::{Entry, EntryId};
use mcman_mmc::{Launcher, LauncherPlaces, LAUNCHER_QUIET_LIMIT};
use mcman_ops::play::{ListedInstance, PlayTarget};
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use tui_input::Input;

use crate::{
    app::{
        commands::Screen,
        crumbs::{crumb, Crumb, Go},
        movement::{Movable, Movement},
        pack::KnownPack,
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest},
        ui::Ui,
        AfterSaving, App, Page,
    },
    play_jobs::{PlayCommand, PlayJob, PlayReply},
    view::{
        footer::{play_hints, Hints},
        play,
    },
    worker::WorkerRequest,
};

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

    fn send(&mut self, job: PlayJob) {
        let manifest = self.pack.file_path().to_owned();
        let Some(page) = self.play_page() else {
            return;
        };
        let command = PlayCommand {
            generation: page.generation,
            manifest,
            target: page.target.clone(),
            job,
        };
        self.jobs.ask(WorkerRequest::Play(Box::new(command)));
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
        self.send(PlayJob::List(self.launcher_search.places.clone()));
    }

    pub(crate) fn play_answered(&mut self, generation: u64, reply: PlayReply) {
        if let PlayReply::Pulled(pulled) = reply {
            return self.pulled(generation, pulled);
        }
        let is_for_this_page = self
            .play_page()
            .is_some_and(|page| page.generation == generation);
        if !is_for_this_page {
            return;
        }
        match reply {
            PlayReply::Listed(listing) => self.listed_instances(listing),
            PlayReply::Created(created) => self.instance_created(created),
            PlayReply::Picked(Err(error)) => self.ui.complain(error),
            PlayReply::Picked(Ok(())) | PlayReply::Pulled(_) => {}
            PlayReply::Launched(outcome) => self.launch_ended(outcome),
            PlayReply::Game(found) => self.looked_for_the_game(found),
            PlayReply::Changes(found) => self.listed_the_changes(found),
            PlayReply::Stopped(stopped) => self.stop_ended(stopped),
        }
    }

    pub(crate) fn play(&mut self, screen: Screen) {
        if let Some(target) = self.target_of(screen).filter(Entry::is_a_client_target) {
            self.open_play(&target);
        }
    }
}

impl PageKeys for PlayPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_play_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        play_hints(app, hints);
        hints.back();
    }
}

impl PageBehaviour for PlayPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        match &mut self.view {
            PlayView::Choosing(chooser) => {
                let length = chooser.selectable().len();

                Some(Movable::List {
                    selected: &mut chooser.selected,
                    length,
                })
            }
            PlayView::Playing(_) => None,
            PlayView::Listing | PlayView::Unavailable(_) => {
                Some(Movable::Text(&mut self.scrolled_past_selection))
            }
        }
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(|frame, area, app| play::draw(frame, area, app, false))
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        if app.entry_page_under(depth).is_none() {
            app.add_crumbs_down_to(&self.entry, Go::Entry(self.entry.clone()), crumbs);
        }
        crumbs.push(crumb(None, "play", Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        match &mut self.view {
            PlayView::Choosing(chooser) => Some(&mut chooser.filter),
            PlayView::Listing | PlayView::Playing(_) | PlayView::Unavailable(_) => None,
        }
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        if let PlayView::Choosing(chooser) = &mut self.view {
            chooser.select_the_first_match();
        }

        None
    }

    fn move_its_own_way(&mut self, movement: Movement) -> Option<PageRequest> {
        let (Movement::Step(by) | Movement::Wheel(by), PlayView::Playing(_)) =
            (movement, &self.view)
        else {
            return None;
        };

        Some(PageRequest::in_app(move |app| {
            app.move_or_scroll_the_session(by);
        }))
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, _depth: usize) -> bool {
        true
    }

    fn entry_for_the_panel(&self) -> Option<&EntryId> {
        Some(&self.entry)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::FollowsTarget {
            name: &self.target,
            entry: &mut self.entry,
        }
    }
}
