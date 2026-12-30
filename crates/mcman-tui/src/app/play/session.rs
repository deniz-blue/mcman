use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use mcman_io::relative_path::RelativePath;
use mcman_mmc::{GameProcess, PendingLaunch};
use mcman_ops::{
    play::{own_files::OwnFiles, ListedInstance, PlayAnswers},
    pull::{
        cache::ChangeCache,
        change::{Change, PullAction},
        FolderChanges,
    },
};

use crate::app::play::PlayOptions;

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

#[derive(Default)]
pub(crate) struct Poll {
    last: Option<Instant>,
    in_flight: bool,
}

impl Poll {
    pub fn starts_if_due(&mut self, now: Instant, between: Duration) -> bool {
        let is_due = !self.in_flight
            && self
                .last
                .is_none_or(|last| now.duration_since(last) >= between);
        self.in_flight |= is_due;

        is_due
    }

    pub fn ended(&mut self, now: Instant) {
        self.in_flight = false;
        self.last = Some(now);
    }

    pub fn ask_again_at_once(&mut self) {
        self.last = None;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlayFocus {
    Instance,
    Launch,
    Kill,
    Restart,
    OpenFolder,
    Keep,
    Replace,
    Change(String),
    File(RelativePath),
    Pull,
    PlayAnyway,
    Backup,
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
    pub unfolded: HashSet<String>,
    pub cursor: Option<PlayFocus>,
    pub cache: Arc<ChangeCache>,
    pub game_poll: Poll,
    pub changes_poll: Poll,
}

pub(crate) fn holds_separate_files(change: &Change) -> bool {
    matches!(change.action, PullAction::CopyToProject { .. }) && change.files.len() > 1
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

    pub fn is_file_picked(&self, change: &Change, file: &RelativePath) -> bool {
        change.can_be_taken()
            && self
                .picks
                .get(file)
                .copied()
                .unwrap_or(change.is_picked_by_default)
    }

    pub fn picked_files<'a>(
        &'a self,
        change: &'a Change,
    ) -> impl Iterator<Item = &'a RelativePath> {
        change
            .files
            .iter()
            .filter(|file| self.is_file_picked(change, file))
    }

    pub fn picked_count(&self) -> usize {
        self.listed_changes()
            .iter()
            .filter(|change| self.picked_files(change).next().is_some())
            .count()
    }

    pub fn picked_changes(&self) -> miette::Result<Vec<Change>> {
        let Some(found) = &self.changes else {
            return Ok(Vec::new());
        };
        let mut taken = Vec::new();
        let mut in_part = Vec::new();

        for change in &found.changes {
            let picked: Vec<String> = self.picked_files(change).map(ToString::to_string).collect();
            if picked.len() == change.files.len() {
                taken.push(change.clone());
            } else {
                in_part.extend(picked);
            }
        }
        if !in_part.is_empty() {
            taken.extend(found.named(&in_part)?);
        }

        Ok(taken)
    }

    pub fn toggle(&mut self, focus: &PlayFocus) {
        let Some(found) = self.changes.clone() else {
            return;
        };
        let files: Vec<(&Change, &RelativePath)> = found
            .changes
            .iter()
            .filter(|change| change.can_be_taken())
            .flat_map(|change| change.files.iter().map(move |file| (change, file)))
            .filter(|(change, file)| match focus {
                PlayFocus::Change(path) => change.path == *path,
                PlayFocus::File(wanted) => *file == wanted,
                _ => false,
            })
            .collect();
        let are_all_picked = files
            .iter()
            .all(|(change, file)| self.is_file_picked(change, file));

        for (_, file) in files {
            self.picks.insert(file.clone(), !are_all_picked);
        }
    }

    fn buttons(&self) -> Vec<PlayFocus> {
        let launch = match (&self.game, &self.question) {
            _ if self.is_building => Vec::new(),
            (Game::Running(_), _) => vec![PlayFocus::Kill, PlayFocus::Restart],
            (Game::Stopped, None) => vec![PlayFocus::Launch],
            _ => Vec::new(),
        };

        launch.into_iter().chain([PlayFocus::OpenFolder]).collect()
    }

    fn change_rows(&self) -> Vec<Vec<PlayFocus>> {
        let mut rows = Vec::new();

        for change in self.listed_changes() {
            rows.push(vec![PlayFocus::Change(change.path.clone())]);
            if holds_separate_files(change) && self.unfolded.contains(&change.path) {
                let files = change.files.iter().cloned();
                rows.extend(files.map(|file| vec![PlayFocus::File(file)]));
            }
        }

        rows
    }

    pub fn focus_rows(&self) -> Vec<Vec<PlayFocus>> {
        let mut rows = vec![vec![PlayFocus::Instance]];
        if matches!(self.question, Some(Question::OwnFiles(_))) && !self.is_building {
            rows.push(vec![PlayFocus::Keep, PlayFocus::Replace]);

            return rows;
        }
        rows.push(self.buttons());
        rows.extend(self.backup.is_some().then(|| vec![PlayFocus::Backup]));
        rows.extend(self.change_rows());

        let mut under_the_changes = Vec::new();
        if self.picked_count() > 0 {
            under_the_changes.push(PlayFocus::Pull);
        }
        if matches!(self.question, Some(Question::PlayUndoesChanges)) && !self.is_building {
            under_the_changes.push(PlayFocus::PlayAnyway);
        }
        if !under_the_changes.is_empty() {
            rows.push(under_the_changes);
        }

        rows
    }

    pub fn selected(&self) -> Option<PlayFocus> {
        let focuses: Vec<PlayFocus> = self.focus_rows().into_iter().flatten().collect();
        if let Some(cursor) = self
            .cursor
            .as_ref()
            .filter(|cursor| focuses.contains(cursor))
        {
            return Some(cursor.clone());
        }
        if matches!(self.question, Some(Question::OwnFiles(_))) || self.is_busy() {
            return None;
        }
        let first_change = || {
            focuses
                .iter()
                .find(|focus| matches!(focus, PlayFocus::Change(_)))
                .cloned()
        };

        match (&self.question, &self.game) {
            (Some(Question::PlayUndoesChanges), _) => first_change(),
            (_, Game::Running(_)) => first_change().or(Some(PlayFocus::OpenFolder)),
            _ => focuses
                .contains(&PlayFocus::Launch)
                .then_some(PlayFocus::Launch),
        }
    }

    pub fn move_down(&mut self, by: isize) {
        let rows = self.focus_rows();
        let selected = self.selected();
        let at = selected.as_ref().and_then(|selected| {
            rows.iter().enumerate().find_map(|(row, focuses)| {
                let column = focuses.iter().position(|focus| focus == selected)?;

                Some((row, column))
            })
        });
        let next = match at {
            Some((row, column)) => {
                let row = row.saturating_add_signed(by).min(rows.len() - 1);
                rows[row].get(column).or_else(|| rows[row].last())
            }
            None if by > 0 => rows.get(1).and_then(|row| row.first()),
            None => rows.first().and_then(|row| row.first()),
        };
        self.cursor = next.cloned().or(selected);
    }

    pub fn move_across(&mut self, by: isize) {
        let rows = self.focus_rows();
        let selected = self.selected();
        let next = match &selected {
            Some(selected) => rows
                .iter()
                .find(|row| row.contains(selected))
                .and_then(|row| {
                    let column = row.iter().position(|focus| focus == selected)?;

                    row.get(column.saturating_add_signed(by).min(row.len() - 1))
                }),
            None => rows
                .get(1)
                .and_then(|row| if by > 0 { row.first() } else { row.last() }),
        };
        self.cursor = next.cloned().or(selected);
    }
}
