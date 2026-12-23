use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Instant,
};

use mcman_edit::{Entry, EntryId, PackDocument, PackHeader};
use mcman_ops::editing::{
    DatedRelease, EntryKey, FilePreview, LockedVersions, OpenPack, PackFile, ProjectInfo,
    ProjectKind, Projects, SavePlan,
};
use ratatui::layout::Position;
use tui_input::Input;

use crate::{
    colors::Colors,
    hits::{Hits, Target},
    icons::{Icon, IconSet},
    rows::{folded_at_first, visible, Row},
    settings::{Settings, SortOrder},
    worker::Command,
};

mod add;
mod changes;
mod disk;
mod keys;
mod mouse;
pub(crate) mod replies;
mod settings;
mod tree;

pub use add::AddWindow;
pub(crate) use disk::path_of as disk_path;
pub use disk::Disk;
pub(crate) use settings::rows as settings_rows;

pub(crate) const SAVING: &str = "saving";

pub struct Details {
    pub id: EntryId,
    pub releases: Option<Vec<DatedRelease>>,
    pub scroll: u16,
}

pub struct Preview {
    pub path: PathBuf,
    pub content: Option<Result<FilePreview, String>>,
    pub scroll: u16,
}

pub enum Mode {
    Tree,
    Filter,
    Add(Box<AddWindow>),
    Side { ids: Vec<EntryId>, selected: usize },
    Details(Details),
    Preview(Preview),
    Diff { plan: SavePlan, scroll: usize },
    Help { scroll: u16 },
    Settings { selected: usize },
    ConfirmQuit,
}

pub struct Notice {
    pub text: String,
    pub is_problem: bool,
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
    pub(crate) disk: Disk,
    pub(crate) marks: HashSet<EntryId>,
    pub(crate) held: Option<EntryId>,
    pub(crate) cursor: usize,
    pub(crate) scroll: usize,
    pub(crate) follows_cursor: bool,
    pub(crate) page: usize,
    pub(crate) filter: Input,
    pub(crate) mode: Mode,
    pub(crate) notice: Option<Notice>,
    pub(crate) busy: Option<&'static str>,
    pub(crate) commands: Vec<Command>,
    pub(crate) searches: u64,
    pub(crate) adding: Option<mcman_edit::Place>,
    pub(crate) lock_problem: Option<String>,
    pub(crate) settings: Settings,
    settings_file: Option<PathBuf>,
    pub(crate) colors: Colors,
    pub(crate) hits: Hits,
    pub(crate) pointer: Option<Position>,
    pub(crate) last_click: Option<(Instant, Target)>,
    pub(crate) wants_editor: Option<PathBuf>,
    quit: bool,
}

impl App {
    pub fn new(pack: OpenPack) -> Self {
        let mut app = Self {
            header: pack.document.header(),
            entries: Vec::new(),
            file: pack.file,
            document: pack.document,
            locked: pack.locked,
            history: Vec::new(),
            projects: Projects::new(),
            folded: HashSet::new(),
            disk: Disk::default(),
            marks: HashSet::new(),
            held: None,
            cursor: 0,
            scroll: 0,
            follows_cursor: true,
            page: 10,
            filter: Input::default(),
            mode: Mode::Tree,
            notice: None,
            busy: None,
            commands: Vec::new(),
            searches: 0,
            adding: None,
            lock_problem: None,
            settings: Settings::default(),
            settings_file: None,
            colors: Colors::default(),
            hits: Hits::default(),
            pointer: None,
            last_click: None,
            wants_editor: None,
            quit: false,
        };
        let entries = app.read_entries();
        folded_at_first(&entries, &mut app.folded);
        app.regraft(entries);
        app.look_up();

        app
    }

    pub fn with_settings(mut self, settings: Settings, file: Option<PathBuf>) -> Self {
        self.settings = settings;
        self.settings_file = file;
        self.reread();

        self
    }

    pub fn with_colors(mut self, colors: Colors) -> Self {
        self.colors = colors;

        self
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

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn document(&self) -> &dyn PackDocument {
        self.document.as_ref()
    }

    pub fn take_commands(&mut self, now: Instant) -> Vec<Command> {
        self.search_when_due(now);
        std::mem::take(&mut self.commands)
    }

    pub fn take_editor_request(&mut self) -> Option<PathBuf> {
        self.wants_editor.take()
    }

    pub(crate) fn icons(&self) -> IconSet {
        self.settings.icons
    }

    pub(crate) fn say(&mut self, icon: Icon, text: &str) {
        self.notice = Some(Notice {
            text: self.icons().before(icon, text),
            is_problem: false,
        });
    }

    pub(crate) fn complain(&mut self, text: impl std::fmt::Display) {
        self.notice = Some(Notice {
            text: self.icons().before(Icon::Error, &text.to_string()),
            is_problem: true,
        });
    }

    pub(crate) fn save_settings(&mut self) {
        let Some(file) = &self.settings_file else {
            return;
        };
        if let Err(error) = self.settings.save(file) {
            let problem = format!("settings not saved: {error}");
            self.complain(problem);
        }
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        !self.document.changes().is_empty() || !self.document.entries_to_resolve_again().is_empty()
    }

    pub(crate) fn root(&self) -> &Path {
        let path = match &self.file {
            PackFile::Manifest(path) | PackFile::Packwiz(path) => path,
        };

        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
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

    pub(crate) fn kind_of(&self, entry: &Entry) -> ProjectKind {
        ProjectKind::in_folder(&entry.folder, &self.header.loaders)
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

    pub(crate) fn sorted(&self, entries: &mut [Entry]) {
        if self.settings.sort == SortOrder::File {
            return;
        }
        sort_by_name(entries, &|entry| self.title(entry).to_lowercase());
    }
}

fn sort_by_name(entries: &mut [Entry], name: &dyn Fn(&Entry) -> String) {
    entries.sort_by_cached_key(|entry| (!entry.kind.holds_entries(), name(entry)));

    for entry in entries {
        if !entry.kind.is_on_disk() {
            sort_by_name(&mut entry.children, name);
        }
    }
}
