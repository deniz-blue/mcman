use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use mcman_io::relative_path::RelativePath;
use mcman_mmc::{GameProcess, PendingLaunch};
use mcman_ops::{
    play::{own_files::OwnFiles, ListedInstance, PlayAnswers},
    pull::{cache::ChangeCache, change::Change, FolderChanges},
};

use crate::app::play::{PlayFocus, PlayOptions, Poll};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Game {
    Unknown,
    Stopped,
    Starting,
    Running(GameProcess),
    Stopping(GameProcess),
}

pub(crate) enum Question {
    OwnFiles(OwnFiles),
    PlayUndoesChanges,
}

pub(crate) struct PlaySession {
    pub listing: PlayOptions,
    pub played_in: ListedInstance,
    pub game: Game,
    pub pending_launch: Option<Box<PendingLaunch>>,
    pub is_building: bool,
    pub is_pulling: bool,
    pub restarts: bool,
    pub answers: PlayAnswers,
    pub question: Option<Question>,
    pub backup: Option<PathBuf>,
    pub changes: Option<Arc<FolderChanges>>,
    pub problem: Option<String>,
    pub problem_listing_changes: Option<String>,
    pub picks: HashMap<RelativePath, bool>,
    pub(super) unfolded: HashSet<String>,
    pub cursor: Option<PlayFocus>,
    pub cache: Arc<ChangeCache>,
    pub game_poll: Poll,
    pub changes_poll: Poll,
}

impl PlaySession {
    pub fn new(listing: PlayOptions, played_in: ListedInstance) -> Self {
        Self {
            listing,
            played_in,
            game: Game::Unknown,
            pending_launch: None,
            is_building: false,
            is_pulling: false,
            restarts: false,
            answers: PlayAnswers::default(),
            question: None,
            backup: None,
            changes: None,
            problem: None,
            problem_listing_changes: None,
            picks: HashMap::new(),
            unfolded: HashSet::new(),
            cursor: None,
            cache: Arc::default(),
            game_poll: Poll::default(),
            changes_poll: Poll::default(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.is_building
            || matches!(
                self.game,
                Game::Unknown | Game::Starting | Game::Stopping(_)
            )
    }

    pub fn has_something_under_way(&self) -> bool {
        self.is_building
            || self.is_pulling
            || matches!(self.game, Game::Starting | Game::Stopping(_))
    }

    pub fn forget_what_was_asked_for(&mut self) {
        self.game_poll = Poll::default();
        self.changes_poll = Poll::default();
        self.is_building = false;
        self.is_pulling = false;
        self.restarts = false;
        self.pending_launch = None;
        if matches!(self.game, Game::Starting | Game::Stopping(_)) {
            self.game = Game::Unknown;
        }
    }

    pub fn listed_changes(&self) -> &[Change] {
        self.changes
            .as_ref()
            .map_or(&[], |found| found.changes.as_slice())
    }
}
