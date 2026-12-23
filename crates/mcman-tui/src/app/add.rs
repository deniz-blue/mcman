use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use mcman_edit::{Edit, EditError, Entry, EntryId, EntryKind, NewAddon, Place};
use mcman_ops::editing::{
    Addition, AdditionRequest, Candidate, FindRequest, Found, Link, PackFile, Present, ProjectKind,
    SourceKind, Then,
};
use mcman_types::Side;
use tui_input::Input;

use crate::{
    app::{App, Mode},
    icons::Icon,
    worker::Command,
};

pub struct AddWindow {
    pub input: Input,
    pub sources: Vec<SourceKind>,
    pub source: usize,
    pub kind: ProjectKind,
    pub found: Vec<Found>,
    pub selected: usize,
    pub behind: Vec<(String, Vec<Found>, usize)>,
    pub heading: Option<String>,
    pub due: Option<Instant>,
    pub generation: u64,
    pub searching: bool,
    pub problem: Option<String>,
}

impl AddWindow {
    pub fn source(&self) -> SourceKind {
        self.sources[self.source]
    }

    fn forget_results(&mut self) {
        self.found.clear();
        self.behind.clear();
        self.heading = None;
        self.selected = 0;
        self.problem = None;
        self.generation = 0;
    }

    fn look_again(&mut self, after: Duration) {
        self.due = Some(Instant::now() + after);
        self.searching = true;
    }
}

fn pause_for(source: SourceKind) -> Duration {
    Duration::from_millis(match source {
        // GitHub allows ten searches a minute without a token.
        SourceKind::GitHub => 800,
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar => 300,
        SourceKind::Maven => 500,
        SourceKind::Url
        | SourceKind::File
        | SourceKind::Folder
        | SourceKind::PaperMc
        | SourceKind::Fabric => 0,
    })
}

fn written_as(source: SourceKind) -> Option<&'static str> {
    Some(match source {
        SourceKind::Modrinth => return None,
        SourceKind::CurseForge => "curseforge",
        SourceKind::Hangar => "hangar",
        SourceKind::GitHub => "github",
        SourceKind::Maven => "maven",
        SourceKind::Url => "download",
        SourceKind::File => "file",
        SourceKind::Folder => "folder",
        SourceKind::PaperMc => "papermc",
        SourceKind::Fabric => "fabric",
    })
}

impl App {
    pub(crate) fn start_adding(&mut self) {
        let folder = self.anchor().map(Entry::inner_folder).unwrap_or_default();
        let kind = ProjectKind::in_folder(&folder, &self.header.loaders);
        let sources = SourceKind::offered(&self.header, self.document.holds_only_downloads());
        let source = sources
            .iter()
            .position(|source| *source == self.settings.add_from)
            .unwrap_or_default();
        let mut window = AddWindow {
            input: Input::default(),
            sources,
            source,
            kind,
            found: Vec::new(),
            selected: 0,
            behind: Vec::new(),
            heading: None,
            due: None,
            generation: 0,
            searching: false,
            problem: None,
        };
        window.look_again(Duration::ZERO);
        self.mode = Mode::Add(Box::new(window));
    }

    pub(crate) fn switch_source(&mut self, to: usize) {
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        window.source = to % window.sources.len();
        window.forget_results();
        window.look_again(Duration::ZERO);
    }

    pub(crate) fn typed_into_add(&mut self) {
        let root = self.root().to_owned();
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        window.forget_results();

        if let Some(link) = Link::read(window.input.value()) {
            let wanted = link.source(&root);
            match window.sources.iter().position(|source| *source == wanted) {
                Some(position) => window.source = position,
                None => {
                    window.due = None;
                    window.searching = false;
                    window.problem = Some(format!("this pack cannot hold a {}", wanted.name()));
                    return;
                }
            }
        }
        window.look_again(pause_for(window.source()));
    }

    pub(super) fn search_when_due(&mut self, now: Instant) {
        let root = self.root().to_owned();
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        if window.due.is_none_or(|due| now < due) {
            return;
        }
        window.due = None;
        self.searches += 1;
        window.generation = self.searches;
        self.commands.push(Command::Find {
            generation: window.generation,
            request: Box::new(FindRequest {
                header: self.header.clone(),
                kind: window.kind,
                source: window.source(),
                text: window.input.value().to_owned(),
                root,
            }),
        });
    }

    pub(crate) fn step_back_in_add(&mut self) {
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        match window.behind.pop() {
            Some((heading, found, selected)) => {
                window.heading = (!heading.is_empty()).then_some(heading);
                window.found = found;
                window.selected = selected;
                window.searching = false;
                window.problem = None;
                self.searches += 1;
                window.generation = self.searches;
            }
            None => self.mode = Mode::Tree,
        }
    }

    pub(crate) fn choose_found(&mut self) {
        let Mode::Add(window) = &mut self.mode else {
            return;
        };
        let Some(found) = window.found.get(window.selected).cloned() else {
            return;
        };
        match found.then {
            Then::Add(candidate) => self.request(candidate),
            Then::Open(drill) => {
                let listed = std::mem::take(&mut window.found);
                let heading = window.heading.replace(found.title).unwrap_or_default();
                window.behind.push((heading, listed, window.selected));
                window.selected = 0;
                window.searching = true;
                window.problem = None;
                window.due = None;
                self.searches += 1;
                window.generation = self.searches;
                self.commands.push(Command::Open {
                    generation: window.generation,
                    drill,
                });
            }
            Then::Type(text) => {
                window.input = Input::new(text);
                self.typed_into_add();
            }
        }
    }

    fn request(&mut self, candidate: Candidate) {
        let Mode::Add(window) = &self.mode else {
            return;
        };
        let kind = window.kind;
        let is_there = written_as(candidate.source_kind())
            .is_some_and(|word| holds(&self.entries, word, &candidate.entry_name()));
        if is_there {
            if let Mode::Add(window) = &mut self.mode {
                window.problem = Some(format!("{} is already there", candidate.title()));
            }
            return;
        }
        let (place, _) = self.place_for(candidate.install_folder(kind), candidate.source_kind());
        let present = |side| self.document.projects_present(&place, side);
        let (PackFile::Manifest(manifest) | PackFile::Packwiz(manifest)) = &self.file;

        self.commands.push(Command::Plan(Box::new(AdditionRequest {
            header: self.header.clone(),
            kind,
            present: Present {
                client: present(Side::Client),
                server: present(Side::Server),
                both: present(Side::Both),
            },
            manifest: manifest.clone(),
            candidate,
        })));
        self.adding = Some(place);
        self.busy = Some("adding");
        self.mode = Mode::Tree;
    }

    pub(crate) fn anchor(&self) -> Option<&Entry> {
        let rows = self.rows();
        let mut index = self.cursor;

        loop {
            let row = rows.get(index)?;
            if !row.entry.kind.is_on_disk() {
                return Some(row.entry);
            }
            let parent = row.parent?;
            index = rows.iter().position(|row| row.entry.id == *parent)?;
        }
    }

    pub(crate) fn place_for(&self, folder: &str, source: SourceKind) -> (Place, String) {
        match source {
            SourceKind::PaperMc | SourceKind::Fabric => (Place::End, "game folder".to_owned()),
            SourceKind::File | SourceKind::Folder => self.place_beside_cursor(),
            _ => self.place_in(folder),
        }
    }

    fn place_beside_cursor(&self) -> (Place, String) {
        match self.anchor() {
            None => (Place::End, "game folder".to_owned()),
            Some(entry) => match entry.kind {
                EntryKind::Directory | EntryKind::Group => {
                    (Place::Into(entry.id.clone()), entry.name.clone())
                }
                _ => (
                    Place::After(entry.id.clone()),
                    match entry.folder.as_str() {
                        "" => "game folder".to_owned(),
                        folder => folder.to_owned(),
                    },
                ),
            },
        }
    }

    fn place_in(&self, folder: &str) -> (Place, String) {
        let current = self.anchor();
        let lineage = current
            .and_then(|entry| lineage(&self.entries, &entry.id))
            .unwrap_or_default();
        let inside = current.map(Entry::inner_folder).unwrap_or_default();
        let in_package = lineage
            .iter()
            .rev()
            .skip(1)
            .any(|entry| entry.kind == EntryKind::Package);
        let already_in = inside.split('/').any(|segment| segment == folder);

        let place = match current {
            Some(entry) if already_in && !in_package => match entry.kind {
                EntryKind::Directory | EntryKind::Group => Place::Into(entry.id.clone()),
                _ => Place::After(entry.id.clone()),
            },
            _ => match directory_nearby(&lineage, folder) {
                Some(id) => Place::Into(id),
                None => Place::End,
            },
        };

        (place, folder.to_owned())
    }

    pub(crate) fn add(&mut self, addition: Addition) {
        let Some(chosen_place) = self.adding.take() else {
            return;
        };
        let before = self.document.duplicate();
        let mut places: HashMap<&str, Place> = HashMap::new();
        if let Some(primary) = addition.addons.first() {
            places.insert(primary.folder, chosen_place);
        }
        let mut added: Vec<NewAddon> = Vec::new();
        let mut first = None;
        let mut problems = Vec::new();

        for addon in addition.addons {
            let place = places.get(addon.folder).cloned().unwrap_or(Place::End);
            let edit = Edit::Add {
                place,
                addon: addon.clone(),
            };

            match self.document.apply(&edit) {
                Ok(id) => {
                    if let Some(id) = id {
                        first.get_or_insert_with(|| id.clone());
                        places.insert(addon.folder, Place::After(id));
                    }
                    added.push(addon);
                }
                Err(EditError::AlreadyExists(path)) => {
                    problems.push(format!("{path} is there for another side"));
                }
                Err(error) => problems.push(error.to_string()),
            }
        }
        if !added.is_empty() {
            self.remember(before);
        }
        self.reread();
        if let Some(id) = first {
            self.reveal(&id);
        }
        self.report(&added, addition.unavailable, problems);
    }

    fn report(&mut self, added: &[NewAddon], unavailable: Vec<String>, mut problems: Vec<String>) {
        let names: Vec<&str> = added.iter().map(|addon| addon.title.as_str()).collect();
        if !unavailable.is_empty() {
            problems.insert(0, format!("no version of {}", unavailable.join(", ")));
        }
        let mut parts = Vec::new();
        if !names.is_empty() {
            parts.push(self.icons().before(Icon::Add, &names.join(", ")));
        }
        let is_problem = !problems.is_empty();
        if is_problem {
            parts.push(self.icons().before(Icon::Error, &problems.join(", ")));
        }
        self.notice = Some(crate::app::Notice {
            text: parts.join("  "),
            is_problem,
        });
    }
}

fn holds(entries: &[Entry], source: &str, name: &str) -> bool {
    entries.iter().any(|entry| {
        !entry.kind.is_on_disk() && entry.source == source && entry.name == name
            || holds(&entry.children, source, name)
    })
}

fn lineage<'a>(entries: &'a [Entry], id: &EntryId) -> Option<Vec<&'a Entry>> {
    entries.iter().find_map(|entry| {
        if entry.id == *id {
            return Some(vec![entry]);
        }
        let mut below = lineage(&entry.children, id)?;
        below.insert(0, entry);

        Some(below)
    })
}

fn directory_nearby(lineage: &[&Entry], folder: &str) -> Option<EntryId> {
    let is_section = |entry: &&&Entry| match entry.kind {
        EntryKind::Group => true,
        EntryKind::Directory => entry.inner_folder() == entry.folder,
        _ => false,
    };

    lineage.iter().rev().filter(is_section).find_map(|section| {
        let directories = Entry::directories_installing_to(&section.children, folder);

        directories.first().map(|directory| directory.id.clone())
    })
}
