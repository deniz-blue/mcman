use std::collections::HashSet;

use mcman_edit::{Edit, Entry, EntryId, EntryKind, Place};
use mcman_types::Side;

use crate::{
    app::{disk::path_of, App, Details, Mode, Preview},
    worker::Command,
};

impl App {
    pub(crate) fn step(&mut self, by: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
        self.follows_cursor = true;
    }

    pub(crate) fn is_open(&self, entry: &Entry) -> bool {
        entry.kind.holds_entries() && !self.folded.contains(&entry.id)
    }

    pub(crate) fn open_or_enter(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if !entry.kind.holds_entries() {
            return;
        }
        let (id, is_open) = (entry.id.clone(), self.is_open(entry));
        let has_children = !entry.children.is_empty();

        match is_open {
            false => self.set_open(&id, true),
            true if has_children => self.step(1),
            true => {}
        }
    }

    pub(crate) fn close_or_leave(&mut self) {
        let rows = self.rows();
        let Some(row) = rows.get(self.cursor) else {
            return;
        };
        let id = row.entry.id.clone();
        let is_open = !row.entry.children.is_empty() && !self.folded.contains(&id);
        let parent = row
            .parent
            .and_then(|parent| rows.iter().position(|row| row.entry.id == *parent));

        match (is_open, parent) {
            (true, _) => self.set_open(&id, false),
            (false, Some(parent)) => {
                self.cursor = parent;
                self.follows_cursor = true;
            }
            (false, None) => {}
        }
    }

    pub(crate) fn toggle_fold(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if entry.kind.holds_entries() {
            let (id, is_open) = (entry.id.clone(), self.is_open(entry));
            self.set_open(&id, !is_open);
        }
    }

    pub(crate) fn toggle_mark(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if !entry.actions.remove {
            return;
        }
        let id = entry.id.clone();

        if !self.marks.remove(&id) {
            self.marks.insert(id);
        }
        self.step(1);
    }

    fn place_at_cursor(&self) -> Place {
        match self.anchor() {
            None => Place::End,
            Some(entry) => match entry.kind {
                EntryKind::Directory | EntryKind::Group => Place::Into(entry.id.clone()),
                _ => Place::After(entry.id.clone()),
            },
        }
    }

    pub(crate) fn pick_up(&mut self) {
        match self.current() {
            Some(entry) if entry.actions.relocate => {
                self.held = Some(entry.id.clone());
                self.marks.clear();
            }
            _ => {}
        }
    }

    pub(crate) fn put_down(&mut self) {
        let Some(id) = self.held.take() else {
            return;
        };
        let place = self.place_at_cursor();

        if matches!(&place, Place::Into(target) | Place::After(target) if *target == id) {
            return;
        }
        if let Some(moved) = self.edit(Edit::Move { id, place }) {
            self.reveal(&moved);
        }
    }

    pub(crate) fn reveal(&mut self, id: &EntryId) {
        unfold_down_to(&self.entries, id, &mut self.folded);
        if let Some(row) = self.rows().iter().position(|row| row.entry.id == *id) {
            self.cursor = row;
            self.follows_cursor = true;
        }
    }

    pub(crate) fn activate(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if entry.kind.holds_entries() {
            return self.toggle_fold();
        }
        if let Some(path) = path_of(entry) {
            self.commands.push(Command::Preview(path.clone()));
            self.mode = Mode::Preview(Preview {
                path,
                content: None,
                scroll: 0,
            });
            return;
        }
        let request = entry.modrinth.as_ref().map(|modrinth| {
            let kind = self.kind_of(entry);
            let loaders = match &modrinth.loader {
                Some(loader) => vec![loader.clone()],
                None => kind.loaders(&self.header.loaders),
            };

            Command::Releases {
                project: modrinth.project.clone(),
                loaders,
                minecraft: self.header.minecraft.clone(),
            }
        });
        self.mode = Mode::Details(Details {
            id: entry.id.clone(),
            releases: None,
            scroll: 0,
        });
        self.commands.extend(request);
    }

    pub(crate) fn edit_file(&mut self) {
        let path = match &self.mode {
            Mode::Preview(preview) => Some(preview.path.clone()),
            _ => self
                .current()
                .filter(|entry| !entry.kind.holds_entries())
                .and_then(path_of),
        };

        self.wants_editor = path.filter(|path| path.is_file());
    }

    pub(crate) fn pick_side(&mut self) {
        let targets = self.chosen_with_a_side();
        let Some(first) = targets.first() else {
            return;
        };
        let choices = self.document.side_choices();
        let position = |wanted| choices.iter().position(|side| *side == wanted);
        let shared = targets
            .iter()
            .all(|target| target.side.own == first.side.own);
        let selected = shared
            .then(|| position(first.side.own))
            .flatten()
            .or_else(|| position(Some(Side::Both)))
            .unwrap_or_default();

        self.mode = Mode::Side {
            ids: targets.into_iter().map(|target| target.id).collect(),
            selected,
        };
    }

    pub(crate) fn set_side(&mut self) {
        let choices = self.document.side_choices();
        let Mode::Side { ids, selected } = &mut self.mode else {
            return;
        };
        let side = choices[*selected];
        let edits: Vec<Edit> = std::mem::take(ids)
            .into_iter()
            .map(|id| Edit::SetSide { id, side })
            .collect();
        self.mode = Mode::Tree;
        self.edit_all(edits);
    }

    pub(crate) fn needed_by(&self, entry: &Entry) -> Vec<String> {
        let mut names = Vec::new();

        if let Some(info) = self.info(entry) {
            self.collect_needing(&self.entries, &info.project_id, &mut names);
        }

        names
    }

    fn collect_needing(&self, entries: &[Entry], project: &str, names: &mut Vec<String>) {
        for entry in entries {
            let needs = self
                .info(entry)
                .is_some_and(|info| info.requires.iter().any(|id| id == project));
            if needs && !names.iter().any(|name| name == self.title(entry)) {
                names.push(self.title(entry).to_owned());
            }
            self.collect_needing(&entry.children, project, names);
        }
    }
}

fn unfold_down_to(entries: &[Entry], id: &EntryId, folded: &mut HashSet<EntryId>) -> bool {
    entries.iter().any(|entry| {
        let inside = unfold_down_to(&entry.children, id, folded);
        if inside {
            folded.remove(&entry.id);
        }

        inside || entry.id == *id
    })
}
