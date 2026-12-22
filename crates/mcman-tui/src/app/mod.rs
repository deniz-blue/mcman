use std::{
    collections::HashSet,
    path::Path,
    time::{Duration, Instant},
};

use mcman_edit::{Entry, EntryId, PackDocument, PackHeader};
use mcman_ops::editing::{
    DatedRelease, EntryKey, LockedVersions, OpenPack, PackFile, ProjectInfo, ProjectKind, Projects,
    SavePlan,
};
use tui_input::Input;

use crate::{
    rows::{folded_at_first, visible, Row},
    worker::Command,
};

mod add;
mod changes;
mod keys;
pub(crate) mod replies;
mod tree;

const DEBOUNCE: Duration = Duration::from_millis(300);
const SAVING: &str = "saving";

pub struct Search {
    pub input: Input,
    pub kind: ProjectKind,
    pub place: mcman_edit::Place,
    pub target: String,
    pub hits: Vec<mcman_api::modrinth::ModrinthSearchHit>,
    pub selected: usize,
    pub due: Option<Instant>,
    pub generation: u64,
    pub searching: bool,
}

pub struct Details {
    pub id: EntryId,
    pub releases: Option<Vec<DatedRelease>>,
    pub scroll: u16,
}

pub enum Mode {
    Tree,
    Filter,
    Search(Box<Search>),
    Side { ids: Vec<EntryId>, selected: usize },
    Details(Details),
    Diff { plan: SavePlan, scroll: usize },
    Help,
    ConfirmQuit,
}

pub struct App {
    pub(crate) file: PackFile,
    pub(crate) document: Box<dyn PackDocument>,
    pub(crate) locked: LockedVersions,
    pub(crate) history: Vec<(Box<dyn PackDocument>, usize)>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) header: PackHeader,
    pub(crate) projects: Projects,
    pub(crate) folded: HashSet<EntryId>,
    pub(crate) marks: HashSet<EntryId>,
    pub(crate) held: Option<EntryId>,
    pub(crate) cursor: usize,
    pub(crate) scroll: usize,
    pub(crate) page: usize,
    pub(crate) filter: Input,
    pub(crate) mode: Mode,
    pub(crate) status: Option<String>,
    pub(crate) busy: Option<&'static str>,
    pub(crate) commands: Vec<Command>,
    pub(crate) searches: u64,
    pub(crate) adding: Option<mcman_edit::Place>,
    pub(crate) lock_problem: Option<String>,
    quit: bool,
}

impl App {
    pub fn new(pack: OpenPack) -> Self {
        let mut entries = pack.document.entries();
        pack.locked.fill(&mut entries);
        let mut folded = HashSet::new();
        folded_at_first(&entries, &mut folded);
        let mut app = Self {
            header: pack.document.header(),
            entries,
            file: pack.file,
            document: pack.document,
            locked: pack.locked,
            history: Vec::new(),
            projects: Projects::new(),
            folded,
            marks: HashSet::new(),
            held: None,
            cursor: 0,
            scroll: 0,
            page: 10,
            filter: Input::default(),
            mode: Mode::Tree,
            status: None,
            busy: None,
            commands: Vec::new(),
            searches: 0,
            adding: None,
            lock_problem: None,
            quit: false,
        };
        app.look_up();

        app
    }

    pub fn has_quit(&self) -> bool {
        self.quit
    }

    pub(crate) fn quit(&mut self) {
        self.quit = true;
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    pub fn document(&self) -> &dyn PackDocument {
        self.document.as_ref()
    }

    pub fn take_commands(&mut self, now: Instant) -> Vec<Command> {
        self.search_when_due(now);
        std::mem::take(&mut self.commands)
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        !self.document.changes().is_empty() || !self.document.entries_to_resolve_again().is_empty()
    }

    pub(crate) fn root(&self) -> &Path {
        let path = match &self.file {
            PackFile::Manifest(path) | PackFile::Packwiz(path) => path,
        };

        path.parent().unwrap_or(Path::new("."))
    }

    pub(crate) fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        self.projects.get(&EntryKey::of(entry)?)
    }

    pub(crate) fn title<'a>(&'a self, entry: &'a Entry) -> &'a str {
        match self.info(entry) {
            Some(info) => &info.title,
            None => &entry.name,
        }
    }

    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        let wanted = self.filter.value().to_lowercase();
        let matches = |entry: &Entry| {
            self.title(entry).to_lowercase().contains(&wanted)
                || entry.name.to_lowercase().contains(&wanted)
        };

        visible(&self.entries, &self.folded, &matches, !wanted.is_empty())
    }

    pub(crate) fn current(&self) -> Option<&Entry> {
        self.rows().get(self.cursor).map(|row| row.entry)
    }
}
