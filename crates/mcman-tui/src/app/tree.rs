use std::{collections::HashSet, path::PathBuf};

use mcman_edit::{Edit, Entry, EntryId, EntryKind, Place};
use mcman_ops::editing::PackFile;

use crate::{
    app::{confirm::lineage, disk::path_of, App, Details, Page, Preview, SideOf},
    worker::Command,
};

impl App {
    pub(crate) fn step(&mut self, by: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
        self.follows_cursor = true;
    }

    pub(crate) fn is_open(&self, entry: &Entry) -> bool {
        entry.holds_entries() && !self.folded.contains(&entry.id)
    }

    pub(crate) fn open_or_enter(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if self.is_the_pack(&entry.id) {
            return self.step(1);
        }
        if !entry.holds_entries() {
            if self.has_panel() && self.has_its_own_page(entry) {
                self.open_row();
            }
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
        if self.is_the_pack(&row.entry.id) {
            return;
        }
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
        if self.can_fold(entry) {
            let (id, is_open) = (entry.id.clone(), self.is_open(entry));
            self.set_open(&id, !is_open);
        }
    }

    pub(crate) fn folders(&self) -> Vec<EntryId> {
        fn walk(app: &App, entries: &[Entry], found: &mut Vec<EntryId>) {
            for entry in entries {
                if app.can_fold(entry) {
                    found.push(entry.id.clone());
                }
                walk(app, &entry.children, found);
            }
        }
        let mut found = Vec::new();
        walk(self, &self.entries, &mut found);

        found
    }

    fn line_to_the_cursor(&self) -> Vec<EntryId> {
        let line = self
            .current()
            .and_then(|entry| lineage(&self.entries, &entry.id));

        line.into_iter()
            .flatten()
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn folders_beside_the_cursor(&self) -> Vec<EntryId> {
        let line = self.line_to_the_cursor();
        if line.is_empty() {
            return Vec::new();
        }
        let mut folders = self.folders();
        folders.retain(|folder| !line.contains(folder));

        folders
    }

    pub(crate) fn can_fold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| !self.folded.contains(id))
    }

    pub(crate) fn can_unfold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| self.folded.contains(id))
    }

    pub(crate) fn fold(&mut self, folders: &[EntryId]) {
        let line = self.line_to_the_cursor();
        self.set_all_open(folders, false);
        let rows = self.rows();
        let nearest = line
            .iter()
            .rev()
            .find_map(|id| rows.iter().position(|row| row.entry.id == *id));
        if let Some(row) = nearest {
            self.cursor = row;
            self.follows_cursor = true;
        }
    }

    pub(crate) fn unfold(&mut self, folders: &[EntryId]) {
        let current = self.current().map(|entry| entry.id.clone());
        self.set_all_open(folders, true);
        if let Some(id) = current {
            self.reveal(&id);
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

    fn place_at_cursor(&self, held: &str) -> Place {
        match self.anchor() {
            None => Place::End,
            Some(entry) => match entry.takes.contains(&held) {
                true => Place::Into(entry.id.clone()),
                false => Place::After(entry.id.clone()),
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
        let held = Entry::find(&self.entries, &id).map_or("", |entry| entry.node);
        let place = self.place_at_cursor(held);

        if matches!(&place, Place::Into(target) | Place::After(target) if *target == id) {
            return;
        }
        if let Some(moved) = self.edit(Edit::Move { id, place }) {
            self.reveal(&moved);
        }
    }

    pub(crate) fn reveal(&mut self, id: &EntryId) {
        unfold_down_to(&self.entries, id, &mut self.folded);

        let row = self.rows().iter().position(|row| row.entry.id == *id);
        if let Some(row) = row {
            self.cursor = row;
            self.follows_cursor = true;
        }
    }

    pub(crate) fn enter_row(&mut self) {
        match self.current().is_some_and(|entry| self.can_fold(entry)) {
            true => self.toggle_fold(),
            false => self.open_row(),
        }
    }

    pub(crate) fn has_its_own_page(&self, entry: &Entry) -> bool {
        let is_use_line = entry.addon_kind().is_some() || entry.kind == EntryKind::Addon;
        let is_of_the_manifest = matches!(self.file, PackFile::Manifest(_))
            && !entry.kind.is_on_disk()
            && entry.kind != EntryKind::File;

        self.is_the_pack(&entry.id) || is_use_line || is_of_the_manifest
    }

    pub(crate) fn open_row(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        let id = entry.id.clone();
        if self.has_its_own_page(entry) {
            return self.open_entry(id);
        }
        match path_of(entry).filter(|_| !entry.holds_entries()) {
            Some(path) => self.preview(id, path),
            None => self.open_page(Page::Details(Details { id, scroll: 0 })),
        }
    }

    pub(crate) fn preview(&mut self, id: EntryId, path: PathBuf) {
        self.commands.push(Command::Preview(path.clone()));
        self.open_page(Page::Preview(Preview {
            id,
            path,
            content: None,
            scroll: 0,
        }));
    }

    pub(crate) fn edit_file(&mut self) {
        let path = match self.page() {
            Page::Preview(preview) => Some(preview.path.clone()),
            Page::Entry(_) => self.entry_on_page().as_ref().and_then(path_of),
            _ => self
                .current()
                .filter(|entry| !entry.holds_entries())
                .and_then(path_of),
        };

        self.wants_editor = path.filter(|path| path.is_file());
    }

    pub(crate) fn pick_side(&mut self) {
        let targets = self.chosen_with_a_side();
        let Some(first) = targets.first() else {
            return;
        };
        let shared = targets
            .iter()
            .all(|target| target.side.own == first.side.own);
        let written = shared.then_some(first.side.own);
        let ids = targets.into_iter().map(|target| target.id).collect();

        self.choose_side(SideOf::Entries(ids), written);
    }

    pub(crate) fn needed_by(&self, entry: &Entry) -> Vec<String> {
        self.entries_needing(entry)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    pub(crate) fn entries_needing(&self, entry: &Entry) -> Vec<(EntryId, String)> {
        let mut needing = Vec::new();

        if let Some(info) = self.info(entry) {
            self.collect_needing(&self.entries, &info.project_id, &mut needing);
        }

        needing
    }

    fn collect_needing(
        &self,
        entries: &[Entry],
        project: &str,
        needing: &mut Vec<(EntryId, String)>,
    ) {
        for entry in entries {
            let needs = self
                .info(entry)
                .is_some_and(|info| info.requires.iter().any(|id| id == project));
            if needs && !needing.iter().any(|(_, name)| *name == self.title(entry)) {
                needing.push((entry.id.clone(), self.title(entry)));
            }
            self.collect_needing(&entry.children, project, needing);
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
