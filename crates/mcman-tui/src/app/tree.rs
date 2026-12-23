use std::collections::HashSet;

use mcman_edit::{Edit, Entry, EntryId, EntryKind, Place};
use mcman_types::Side;

use crate::{
    app::{disk::path_of, App, Details, Page, Preview, SideOf, SidePage},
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

    fn has_children(&self, entry: &Entry) -> bool {
        match self.is_the_pack(&entry.id) {
            true => !self.entries.is_empty(),
            false => !entry.children.is_empty(),
        }
    }

    pub(crate) fn open_or_enter(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if !entry.kind.holds_entries() {
            return;
        }
        let (id, is_open) = (entry.id.clone(), self.is_open(entry));
        let has_children = self.has_children(entry);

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
        let is_open = self.has_children(row.entry) && !self.folded.contains(&id);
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
        if unfold_down_to(&self.entries, id, &mut self.folded) {
            self.folded.remove(&self.top.id);
        }
        if let Some(row) = self.rows().iter().position(|row| row.entry.id == *id) {
            self.cursor = row;
            self.follows_cursor = true;
        }
    }

    pub(crate) fn activate(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if self.is_the_pack(&entry.id) {
            return self.open_page(Page::Pack { scroll: 0 });
        }
        if entry.kind.holds_entries() {
            return self.toggle_fold();
        }
        if let Some(path) = path_of(entry) {
            let id = entry.id.clone();
            self.commands.push(Command::Preview(path.clone()));
            self.open_page(Page::Preview(Preview {
                id,
                path,
                content: None,
                scroll: 0,
            }));
            return;
        }
        let entry = entry.clone();
        if self.open_project_of_entry(&entry) {
            return;
        }
        let request = entry.modrinth.as_ref().map(|modrinth| {
            let kind = self.kind_of(&entry);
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
        let id = entry.id.clone();
        self.open_page(Page::Details(Details {
            id,
            releases: None,
            scroll: 0,
        }));
        self.commands.extend(request);
    }

    pub(crate) fn edit_file(&mut self) {
        let path = match self.page() {
            Page::Preview(preview) => Some(preview.path.clone()),
            _ => self
                .current()
                .filter(|entry| !entry.kind.holds_entries())
                .and_then(path_of),
        };

        self.wants_editor = path.filter(|path| path.is_file());
    }

    pub(crate) fn pick_side(&mut self) {
        self.pick_side_of(self.chosen_with_a_side());
    }

    pub(crate) fn pick_side_of(&mut self, targets: Vec<Entry>) {
        let Some(first) = targets.first() else {
            return;
        };
        let shared = targets
            .iter()
            .all(|target| target.side.own == first.side.own);
        let selected = self.side_position(shared.then_some(first.side.own));
        let ids = targets.into_iter().map(|target| target.id).collect();

        self.open_page(Page::Side(SidePage {
            of: SideOf::Entries(ids),
            selected,
        }));
    }

    pub(crate) fn side_position(&self, wanted: Option<Option<Side>>) -> usize {
        let choices = self.document.side_choices();
        let position = |wanted| choices.iter().position(|side| *side == wanted);

        wanted
            .and_then(position)
            .or_else(|| position(Some(Side::Both)))
            .unwrap_or_default()
    }

    pub(crate) fn set_side(&mut self) {
        let choices = self.document.side_choices();
        let Some(Page::Side(page)) = self.page_mut() else {
            return;
        };
        let side = choices[page.selected];
        let of = std::mem::replace(&mut page.of, SideOf::Addition);
        self.back();

        match of {
            SideOf::Addition => {
                if let Some(Page::Confirm(confirm)) = self.page_mut() {
                    confirm.side = Some(side);
                }
            }
            SideOf::Entries(ids) => {
                let edits = ids.into_iter().map(|id| Edit::SetSide { id, side });
                self.edit_all(edits);
            }
        }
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
            if needs && !needing.iter().any(|(_, name)| name == self.title(entry)) {
                needing.push((entry.id.clone(), self.title(entry).to_owned()));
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
