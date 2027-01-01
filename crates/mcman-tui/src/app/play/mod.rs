use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use mcman_check::summary::CheckSummary;
use mcman_edit::{Entry, EntryId};
use mcman_editing::{lock::LockedVersions, open::OpenPack};
use mcman_mmc::{Launcher, LauncherPlaces, LAUNCHER_QUIET_LIMIT};
use mcman_model::{addons::AddonKind, manifest::TargetType};
use mcman_ops::play::{
    own_files::OwnFilesAnswer, ListedInstance, PlayAnswers, PlayOutcome, PlayTarget,
};
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use tui_input::Input;

use crate::{
    app::{
        changes::same_entry,
        commands::Screen,
        crumbs::{crumb, Crumb, Go},
        movement::{Movable, Movement},
        pack::KnownPack,
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest},
        ui::Ui,
        App, FindingsPage, Page,
    },
    icons::Icon,
    play_jobs::{PlayCommand, PlayJob, PlayReply, Sighting},
    view::{
        footer::{play_hints, Hints},
        play,
        text::TextScroll,
    },
    worker::{ManifestCommand, WorkerRequest},
};

mod chooser;
mod keys;
mod session;

pub(crate) use chooser::{ChoiceRow, Chooser};
pub(crate) use session::{holds_separate_files, Game, PlayFocus, PlaySession, Question};

const BETWEEN_LOOKS: Duration = Duration::from_secs(1);
const BETWEEN_LOOKS_WHILE_STARTING: Duration = Duration::from_millis(300);
const NO_GAME_CAME: &str = "the game did not start, check Prism";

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

pub(crate) enum AfterSaving {
    Quit,
    Play(String),
    Build(String),
    Check,
}

pub(crate) fn is_a_target(entry: &Entry) -> bool {
    entry.target().is_some()
}

pub(crate) fn is_a_client_target(entry: &Entry) -> bool {
    entry
        .target()
        .is_some_and(|target| target.kind == TargetType::Client)
}

fn target_named<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    Entry::walk(entries).find(|entry| is_a_target(entry) && entry.name == name)
}

fn addon_named<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    Entry::walk(entries).find(|entry| {
        entry.addon_item().is_some() && !entry.is_copied_folder() && entry.name == name
    })
}

impl App {
    pub fn with_launcher_places(mut self, places: LauncherPlaces) -> Self {
        self.ui.launcher_search.places = places;

        self
    }

    pub fn with_launcher_quiet_limit(mut self, limit: Duration) -> Self {
        self.ui.launcher_search.quiet_limit = limit;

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

    pub(crate) fn saves_first(&mut self, then: AfterSaving) -> bool {
        if !self.is_unsaved() {
            return false;
        }
        self.back_to(0);
        self.save(Some(then));

        true
    }

    pub(crate) fn carry_on_after_saving(&mut self) {
        let Some(then) = self.ui.after_saving.take() else {
            return;
        };
        let name = match &then {
            AfterSaving::Quit => return self.ui.quit(),
            AfterSaving::Check => return self.check_the_pack(),
            AfterSaving::Play(name) | AfterSaving::Build(name) => name,
        };
        let Some(target) = target_named(&self.pack.entries, name).cloned() else {
            return;
        };
        self.reveal(&target.id);
        match then {
            AfterSaving::Play(_) => self.open_play(&target),
            AfterSaving::Build(_) => self.build_target(&target),
            AfterSaving::Quit | AfterSaving::Check => {}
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
        self.ui
            .worker_requests
            .push(WorkerRequest::Play(Box::new(command)));
    }

    pub(crate) fn open_play(&mut self, target: &Entry) {
        if self.ui.busy.is_some() || self.saves_first(AfterSaving::Play(target.name.clone())) {
            return;
        }
        let generation = self.ui.next_generation();
        self.open_page(Page::Play(Box::new(PlayPage {
            entry: target.id.clone(),
            target: target.name.clone(),
            generation,
            view: PlayView::Listing,
            scrolled_past_selection: 0,
        })));
        self.send(PlayJob::List(self.ui.launcher_search.places.clone()));
    }

    pub(crate) fn build_target(&mut self, target: &Entry) {
        if self.ui.busy.is_some() || self.saves_first(AfterSaving::Build(target.name.clone())) {
            return;
        }
        self.ui.notice = None;
        self.ui.busy = Some("building");
        self.ui
            .worker_requests
            .push(WorkerRequest::Manifest(ManifestCommand::Build {
                manifest: self.pack.file_path().to_owned(),
                target: target.name.clone(),
            }));
    }

    pub(crate) fn check_the_pack(&mut self) {
        if self.ui.busy.is_some() || self.saves_first(AfterSaving::Check) {
            return;
        }
        self.ui.notice = None;
        self.ui.busy = Some("checking");
        self.ui
            .worker_requests
            .push(WorkerRequest::Manifest(ManifestCommand::Check(
                self.pack.file_path().to_owned(),
            )));
    }

    pub(crate) fn checked(&mut self, checked: Result<(CheckSummary, Option<String>), String>) {
        self.ui.busy = None;
        let (summary, problem) = match checked {
            Ok(checked) => checked,
            Err(error) => return self.ui.complain(error),
        };
        self.read_the_lockfile_again();
        if summary.groups.is_empty() {
            self.ui.say(Icon::Done, &summary.counts());
        } else {
            self.back_to(0);
            self.open_page(Page::Findings(Box::new(FindingsPage {
                summary,
                scroll: TextScroll::default(),
            })));
        }
        if let Some(problem) = problem {
            self.ui.complain(problem);
        }
    }

    pub(crate) fn built(&mut self, target: &str, built: Result<(), String>) {
        self.ui.busy = None;
        match built {
            Ok(()) => {
                self.ui.say(Icon::Done, &format!("built {target}"));
                self.read_the_lockfile_again();
            }
            Err(error) => self.ui.complain(error),
        }
    }

    pub(crate) fn read_the_lockfile_again(&mut self) {
        self.ui
            .worker_requests
            .push(WorkerRequest::Manifest(ManifestCommand::ReadLockfile(
                self.pack.file_path().to_owned(),
            )));
    }

    pub(crate) fn lockfile_read(&mut self, locked: Result<LockedVersions, String>) {
        if let Ok(locked) = locked {
            self.pack.locked = locked;
            self.reread();
        }
    }

    pub(crate) fn watch_the_game(&mut self, now: Instant) {
        let quiet_limit = self.ui.launcher_search.quiet_limit;
        let Some(session) = self.session_mut() else {
            return;
        };
        let between = match session.game {
            Game::Starting => BETWEEN_LOOKS_WHILE_STARTING,
            _ => BETWEEN_LOOKS,
        };
        let looks_for_the_game = !matches!(session.game, Game::Stopping(_))
            && session.game_poll.starts_if_due(now, between);
        let lists_changes = !session.is_building
            && !session.is_pulling
            && session.changes_poll.starts_if_due(now, BETWEEN_LOOKS);
        let instance = session.played_in.instance.clone();
        let pending_launch = if looks_for_the_game && session.game == Game::Starting {
            session.pending_launch.take()
        } else {
            None
        };
        let cache = Arc::clone(&session.cache);

        if looks_for_the_game {
            self.send(PlayJob::LookForTheGame {
                instance: instance.clone(),
                pending_launch,
                quiet_limit,
            });
        }
        if lists_changes {
            self.send(PlayJob::ListChanges { instance, cache });
        }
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

    fn listed_instances(&mut self, listing: Result<PlayOptions, String>) {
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
        self.send(PlayJob::List(self.ui.launcher_search.places.clone()));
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
                self.send(PlayJob::Pick(instance));
            }
            Some(ChoiceRow::New) => {
                let Some(launcher) = chooser.listing.launchers.first().cloned() else {
                    return;
                };
                let target = &chooser.listing.target;
                let new = target.new_instance(&target.project_name);
                page.view = PlayView::Listing;
                self.send(PlayJob::Create(launcher, new));
            }
            Some(ChoiceRow::Launcher(_)) | None => {}
        }
    }

    fn instance_created(&mut self, created: Result<(), String>) {
        match created {
            Ok(()) => self.send(PlayJob::List(self.ui.launcher_search.places.clone())),
            Err(error) => {
                if let Some(page) = self.play_page_mut() {
                    page.view = PlayView::Unavailable(error);
                }
            }
        }
    }

    pub(crate) fn activate_play_focus(&mut self) {
        let Some(focus) = self.session().and_then(PlaySession::selected) else {
            return;
        };
        match focus {
            PlayFocus::Instance => self.switch_instance(),
            PlayFocus::Launch => self.launch(),
            PlayFocus::Kill => self.kill_the_game(),
            PlayFocus::Restart => self.restart_the_game(),
            PlayFocus::OpenFolder => self.open_the_game_folder(),
            PlayFocus::Keep => self.answer_about_own_files(OwnFilesAnswer::Keep),
            PlayFocus::Replace => self.answer_about_own_files(OwnFilesAnswer::Replace),
            PlayFocus::Change(_) | PlayFocus::File(_) | PlayFocus::Pull => self.pull_the_picked(),
            PlayFocus::PlayAnyway => self.play_over_the_changes(),
            PlayFocus::Backup => self.open_the_backup(),
        }
    }

    pub(crate) fn launch(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.is_building || !matches!(session.game, Game::Stopped) {
            return;
        }
        session.is_building = true;
        session.question = None;
        session.problem = None;
        let job = PlayJob::Launch {
            listed: session.played_in.clone(),
            answers: session.answers,
            cache: Arc::clone(&session.cache),
        };
        self.send(job);
    }

    fn answer_about_own_files(&mut self, answer: OwnFilesAnswer) {
        if let Some(session) = self.session_mut() {
            session.answers.own_files = Some(answer);
            session.cursor = None;
        }
        self.launch();
    }

    fn play_over_the_changes(&mut self) {
        if let Some(session) = self.session_mut() {
            session.answers.build_over_changes = true;
            session.cursor = None;
        }
        self.launch();
    }

    fn launch_ended(&mut self, outcome: Result<PlayOutcome, String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.is_building = false;
        match outcome {
            Ok(PlayOutcome::AlreadyRunning(game)) => session.game = Game::Running(game),
            Ok(PlayOutcome::AskAboutOwnFiles(own)) => {
                session.question = Some(Question::OwnFiles(own));
                session.cursor = None;
            }
            Ok(PlayOutcome::AskAboutChanges(found)) => {
                session.changes = Some(Arc::new(found));
                session.question = Some(Question::PlayUndoesChanges);
                session.cursor = None;
            }
            Ok(PlayOutcome::Launched {
                backup,
                pending_launch,
            }) => {
                session.game = Game::Starting;
                session.pending_launch = Some(Box::new(pending_launch));
                session.answers = PlayAnswers::default();
                session.backup = backup.or(session.backup.take());
                session.game_poll.ask_again_at_once();
                self.read_the_lockfile_again();
            }
            Err(error) => session.problem = Some(error),
        }
    }

    fn looked_for_the_game(&mut self, seen: Result<Sighting, String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.game_poll.ended(Instant::now());
        if matches!(session.game, Game::Stopping(_)) {
            return;
        }
        match seen {
            Ok(Sighting::Game(game)) => {
                session.problem.take_if(|problem| problem == NO_GAME_CAME);
                session.game = Game::Running(game);
            }
            Ok(Sighting::Preparing(pending_launch)) => {
                if session.game == Game::Starting {
                    session.pending_launch = Some(pending_launch);
                }
            }
            Ok(Sighting::NoGame) if session.game == Game::Starting => {}
            Ok(Sighting::NoGame | Sighting::LauncherGone) => session.game = Game::Stopped,
            Ok(Sighting::NoGameComing) => {
                session.game = Game::Stopped;
                session.problem = Some(NO_GAME_CAME.to_owned());
            }
            Err(error) => {
                session.game = Game::Stopped;
                session.problem = Some(error);
            }
        }
    }

    fn listed_the_changes(
        &mut self,
        found: Result<Option<mcman_ops::pull::FolderChanges>, String>,
    ) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.changes_poll.ended(Instant::now());
        if session.is_building || session.is_pulling {
            return;
        }
        match found {
            Ok(found) => {
                if let Some(settled) = session.problem_listing_changes.take() {
                    session.problem.take_if(|problem| *problem == settled);
                }
                let has_none = found.as_ref().is_none_or(|found| found.changes.is_empty());
                if has_none && matches!(session.question, Some(Question::PlayUndoesChanges)) {
                    session.question = None;
                }
                session.changes = found.map(Arc::new);
            }
            Err(error) => session.problem_listing_changes = Some(error),
        }
    }

    pub(crate) fn kill_the_game(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        let Game::Running(game) = session.game.clone() else {
            return;
        };
        session.game = Game::Stopping(game.clone());
        session.problem = None;
        self.send(PlayJob::Stop(game));
    }

    fn restart_the_game(&mut self) {
        if let Some(session) = self.session_mut() {
            session.restarts = true;
            session.cursor = None;
        }
        self.kill_the_game();
    }

    fn stop_ended(&mut self, stopped: Result<(), String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.changes_poll.ask_again_at_once();
        let restarts = std::mem::take(&mut session.restarts);
        match stopped {
            Ok(()) => {
                session.game = Game::Stopped;
                if restarts {
                    self.launch();
                }
            }
            Err(error) => {
                session.game = Game::Unknown;
                session.game_poll.ask_again_at_once();
                session.problem = Some(error);
            }
        }
    }

    pub(crate) fn pull_the_picked(&mut self) {
        let file = self.pack.file.clone();
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.is_pulling || session.is_building {
            return;
        }
        let taken = match session.picked_changes() {
            Ok(taken) => taken,
            Err(error) => {
                session.problem = Some(error.to_string());
                return;
            }
        };
        let Some(found) = session.changes.clone().filter(|_| !taken.is_empty()) else {
            return;
        };
        session.is_pulling = true;
        session.problem = None;
        self.send(PlayJob::Pull { file, found, taken });
    }

    fn pulled(&mut self, generation: u64, pulled: Result<(Box<OpenPack>, usize), String>) {
        let is_for_this_page = self
            .play_page()
            .is_some_and(|page| page.generation == generation);
        match pulled {
            Ok((pack, count)) => {
                self.take_in_the_pulled_pack(*pack);
                self.ui.say(Icon::Done, &format!("pulled {count}"));
                if let Some(session) = self.session_mut().filter(|_| is_for_this_page) {
                    session.is_pulling = false;
                    session.changes = None;
                    session.question = None;
                    session.cursor = None;
                    session.picks.clear();
                    session.changes_poll.ask_again_at_once();
                }
            }
            Err(error) => {
                if let Some(session) = self.session_mut().filter(|_| is_for_this_page) {
                    session.is_pulling = false;
                    session.changes_poll.ask_again_at_once();
                    session.problem = Some(error);
                } else {
                    self.ui.complain(error);
                }
            }
        }
    }

    fn take_in_the_pulled_pack(&mut self, pack: OpenPack) {
        if self.is_unsaved() {
            return;
        }
        let entries_before = self.pack.entries.clone();
        let open_pages = std::mem::take(&mut self.pages);
        self.replace_the_pack(pack);

        for mut page in open_pages {
            if !self.point_at_the_same_entries(&mut page, &entries_before) {
                break;
            }
            self.pages.push(page);
        }
    }

    fn point_at_the_same_entries(&mut self, page: &mut Page, entries_before: &[Entry]) -> bool {
        match page.behaviour_mut().after_a_reload() {
            AfterReload::Stays => true,
            AfterReload::Closes => false,
            AfterReload::FollowsTarget { name, entry } => {
                let Some(target) = target_named(&self.pack.entries, name) else {
                    return false;
                };
                *entry = target.id.clone();
                self.reveal(entry);
                true
            }
            AfterReload::Follows(id) => match same_entry(entries_before, &self.pack.entries, id) {
                Some(found) => {
                    *id = found;
                    true
                }
                None => false,
            },
        }
    }

    fn open_the_game_folder(&mut self) {
        let folder = self
            .session()
            .map(|session| session.played_in.instance.game_folder());
        self.ui.open_folder(folder);
    }

    fn open_the_backup(&mut self) {
        let folder = self.session().and_then(|session| session.backup.clone());
        self.ui.open_folder(folder);
    }

    pub(crate) fn play(&mut self, screen: Screen) {
        if let Some(target) = self.target_of(screen).filter(is_a_client_target) {
            self.open_play(&target);
        }
    }

    pub(crate) fn build(&mut self, screen: Screen) {
        if let Some(target) = self.target_of(screen) {
            self.build_target(&target);
        }
    }

    pub(crate) fn target_of(&self, screen: Screen) -> Option<Entry> {
        screen
            .entry(self)
            .filter(|entry| is_a_target(entry) && self.pack.document.manifest().is_some())
    }
}

impl KnownPack {
    pub(crate) fn kind_of_the_addon_named(&self, name: &str) -> Option<AddonKind> {
        addon_named(&self.entries, name)?.addon_kind()
    }
}

impl Ui {
    pub(crate) fn open_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(folder) = folder {
            self.to_open.url = Some(folder.display().to_string());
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
