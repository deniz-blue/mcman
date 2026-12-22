use std::time::Instant;

use mcman_edit::{Edit, EditError, NewAddon, Place};
use mcman_ops::editing::{Addition, Present, ProjectKind};
use mcman_types::Side;
use tui_input::Input;

use crate::{
    app::{App, Mode, Search, DEBOUNCE},
    worker::Command,
};

impl App {
    pub(crate) fn start_adding(&mut self) {
        let place = self.place_at_cursor();
        let folder = match self.current() {
            Some(entry) if matches!(place, Place::Into(_)) => inner_folder(entry),
            Some(entry) => entry.folder.clone(),
            None => String::new(),
        };
        let target = match (self.current(), &place) {
            (Some(entry), Place::Into(_)) => format!("into {}", entry.name),
            (Some(entry), _) => format!("after {}", self.title(entry)),
            (None, _) => "at the end".to_owned(),
        };

        self.mode = Mode::Search(Box::new(Search {
            input: Input::default(),
            kind: ProjectKind::in_folder(&folder, &self.header.loaders),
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
        let present = |side| self.document.present_wherever(&search.place, side);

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

    /// Adds the project and what it lacks as one step to undo.
    pub(crate) fn add(&mut self, addition: Addition) {
        let Some(mut place) = self.adding.take() else {
            return;
        };
        let before = self.document.duplicate();
        let mut added: Vec<NewAddon> = Vec::new();
        let mut first = None;
        let mut problems = Vec::new();

        for addon in addition.addons {
            let edit = Edit::Add {
                place: place.clone(),
                addon: addon.clone(),
            };

            match self.document.apply(&edit) {
                Ok(id) => {
                    if let Some(id) = id {
                        first.get_or_insert_with(|| id.clone());
                        place = Place::After(id);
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
            self.history.push(before);
        }
        self.reread();
        if let Some(id) = first {
            self.reveal(&id);
        }
        self.status = Some(summary(&added, addition.unavailable, problems));
    }
}

fn inner_folder(entry: &mcman_edit::Entry) -> String {
    let name = entry.name.trim_start_matches("./").trim_matches('/');

    match (entry.kind, entry.folder.as_str()) {
        (mcman_edit::EntryKind::Group, folder) => folder.to_owned(),
        (_, "") => name.to_owned(),
        (_, folder) => format!("{folder}/{name}"),
    }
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
