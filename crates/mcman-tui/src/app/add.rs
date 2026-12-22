use std::{collections::HashMap, time::Instant};

use mcman_edit::{Edit, EditError, Entry, EntryId, EntryKind, NewAddon, Place};
use mcman_ops::editing::{Addition, Present, ProjectKind};
use mcman_types::Side;
use tui_input::Input;

use crate::{
    app::{App, Mode, Search, DEBOUNCE},
    worker::Command,
};

impl App {
    pub(crate) fn start_adding(&mut self) {
        let current = self.current();
        let lineage = current
            .and_then(|entry| lineage(&self.entries, &entry.id))
            .unwrap_or_default();
        let folder = current.map(Entry::inner_folder).unwrap_or_default();
        let kind = ProjectKind::in_folder(&folder, &self.header.loaders);
        let in_package = lineage
            .iter()
            .rev()
            .skip(1)
            .any(|entry| entry.kind == EntryKind::Package);
        let holds_kind = folder.split('/').any(|segment| segment == kind.folder());

        let (place, target) = match current {
            Some(entry) if holds_kind && !in_package => {
                let place = self.place_at_cursor();
                let target = match place {
                    Place::Into(_) => format!("into {}", entry.name),
                    _ => format!("after {}", self.title(entry)),
                };
                (place, target)
            }
            _ => {
                let place = match directory_nearby(&lineage, kind.folder()) {
                    Some(id) => Place::Into(id),
                    None => Place::End,
                };
                (place, format!("into {}", kind.folder()))
            }
        };

        self.mode = Mode::Search(Box::new(Search {
            input: Input::default(),
            kind,
            place,
            target,
            hits: Vec::new(),
            selected: 0,
            due: None,
            generation: 0,
            searching: false,
        }));
    }

    pub(crate) fn search_changed(&mut self) {
        if let Mode::Search(search) = &mut self.mode {
            search.due = Some(Instant::now() + DEBOUNCE);
        }
    }

    pub(super) fn search_when_due(&mut self, now: Instant) {
        let Mode::Search(search) = &mut self.mode else {
            return;
        };
        if search.due.is_none_or(|due| now < due) {
            return;
        }
        search.due = None;
        self.searches += 1;
        search.generation = self.searches;
        search.searching = true;
        self.commands.push(Command::Search {
            generation: search.generation,
            header: self.header.clone(),
            kind: search.kind,
            text: search.input.value().to_owned(),
        });
    }

    pub(crate) fn choose_hit(&mut self) {
        let Mode::Search(search) = &self.mode else {
            return;
        };
        let Some(hit) = search.hits.get(search.selected) else {
            return;
        };
        let present = |side| self.document.projects_present(&search.place, side);

        self.commands.push(Command::Plan {
            header: self.header.clone(),
            kind: search.kind,
            project: hit.project_id.0.clone(),
            present: Present {
                client: present(Side::Client),
                server: present(Side::Server),
                both: present(Side::Both),
            },
        });
        self.adding = Some(search.place.clone());
        self.busy = Some("adding");
        self.mode = Mode::Tree;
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
        self.status = Some(summary(&added, addition.unavailable, problems));
    }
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

fn summary(added: &[NewAddon], unavailable: Vec<String>, problems: Vec<String>) -> String {
    let names: Vec<&str> = added.iter().map(|addon| addon.title.as_str()).collect();
    let mut parts = Vec::new();

    if !names.is_empty() {
        parts.push(format!("added {}", names.join(", ")));
    }
    if !unavailable.is_empty() {
        parts.push(format!("no version of {}", unavailable.join(", ")));
    }
    parts.extend(problems);

    parts.join(" · ")
}
