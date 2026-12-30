use std::{
    collections::{hash_map::Entry as Slot, HashMap, HashSet},
    path::Path,
};

use mcman_edit::{kdl::KdlPack, Edit, Entry, EntryId, PackDocument, ReleaseFile};
use mcman_editing::{describe::DescriptionKey, lookup::EntryKey};
use mcman_kdl::DecodeError;
use mcman_model::addons::modrinth::ModrinthAddon;

use crate::{
    app::{commands::Screen, contents_summary, AfterSaving, App, Lookup, Page, SAVING},
    icons::Icon,
    worker::{DiskRead, SaveCommand, WorkerRequest},
};

impl App {
    pub(crate) fn edited(&mut self, file: &Path, problem: Option<String>) {
        if file == self.file_path() && !self.is_unsaved() {
            self.reload_from_disk();
        }
        self.redraw_disk();
        let mut is_previewed = false;
        for page in &mut self.pages {
            if let Page::Preview(preview) = page {
                if preview.path == file {
                    preview.content = None;
                    is_previewed = true;
                }
            }
        }
        if is_previewed {
            self.commands
                .push(WorkerRequest::Disk(DiskRead::Preview(file.to_owned())));
        }
        if let Some(problem) = problem {
            self.complain(problem);
        }
    }

    pub(crate) fn look_up(&mut self) {
        self.commands.push(WorkerRequest::LookUp {
            header: self.header.clone(),
            entries: self.entries.clone(),
        });
    }

    pub(crate) fn identify_files(&mut self) {
        self.document.identify_files(&self.identified);
        let mut hashes = self.document.hashes_to_identify();
        hashes.retain(|hash| self.asked_to_identify.insert(hash.clone()));

        if !hashes.is_empty() {
            self.commands.push(WorkerRequest::IdentifyFiles(hashes));
        }
    }

    pub(crate) fn files_identified(&mut self, found: HashMap<String, ModrinthAddon>) {
        self.identified.extend(found);
        self.document.identify_files(&self.identified);
        for (document, _) in &mut self.history {
            document.identify_files(&self.identified);
        }
        self.reread();
    }

    pub(crate) fn edit(&mut self, edit: &Edit) -> Option<EntryId> {
        let before = self.document.duplicate();

        match self.document.apply(edit) {
            Ok(id) => {
                if self.differs_from(before.as_ref()) {
                    self.remember(before);
                }
                self.reread();
                id
            }
            Err(error) => {
                self.complain(error);
                None
            }
        }
    }

    fn differs_from(&self, before: &dyn PackDocument) -> bool {
        self.document.entries() != before.entries() || self.document.changes() != before.changes()
    }

    pub(crate) fn remember(&mut self, before: Box<dyn PackDocument>) {
        self.history.push((before, self.cursor));
        self.marks.clear();
    }

    pub(crate) fn details_of(&self, entry: &Entry) -> Vec<(&'static str, String)> {
        let mut details = self.document.details(&entry.id);
        details.extend(self.locked.details(entry));

        details
    }

    pub(crate) fn read_entries(&self) -> Vec<Entry> {
        let mut entries = self.document.entries();
        self.locked.fill(&mut entries);
        self.sorted(&mut entries);

        entries
    }

    pub(crate) fn reread(&mut self) {
        self.reached_by_targets.get_mut().clear();
        let entries = self.read_entries();
        let written = without_disk(&self.entries);
        self.folded = same_folders(&written, &entries, &self.folded);
        self.regraft(entries);
        self.read_header();
        self.top = self.document.pack_entry();
        self.reread_problems();
        let rows = self.rows().len();
        self.cursor = self.cursor.min(rows.saturating_sub(1));
        self.keep_the_panel_entry_in_the_tree();

        let unknown = self.any_unknown(&self.entries);
        if unknown {
            self.look_up();
        }
        self.describe_new_rows();
    }

    pub(crate) fn describe_new_rows(&mut self) {
        let mut new = Vec::new();
        for addon in Entry::walk(&self.entries).filter_map(Entry::addon) {
            if let Slot::Vacant(slot) = self.descriptions.entry(DescriptionKey::of(addon)) {
                slot.insert(None);
                new.push(addon.clone());
            }
        }
        let asked = new
            .iter()
            .map(|addon| (DescriptionKey::of(addon), Lookup::WithTheRows));
        self.lookups.extend(asked);

        if !new.is_empty() {
            self.commands.push(WorkerRequest::DescribeRows(new));
        }
    }

    pub(crate) fn reread_problems(&mut self) {
        self.problems = self.document.manifest().map_or_else(Vec::new, |manifest| {
            let problems = manifest.problems();

            problems
                .iter()
                .map(|problem| problem_line(manifest, problem))
                .collect()
        });
        self.top.problem = self.problems.first().cloned();
    }

    fn any_unknown(&self, entries: &[Entry]) -> bool {
        Entry::walk(entries)
            .any(|entry| EntryKey::of(entry).is_some_and(|key| !self.projects.contains_key(&key)))
    }

    pub(crate) fn undo(&mut self) {
        self.notice = None;
        match self.history.pop() {
            Some((document, cursor)) => {
                self.document = document;
                self.cursor = cursor;
                self.marks.clear();
                self.held = None;
                self.reread();
            }
            None => self.say(Icon::Undo, "nothing to undo"),
        }
    }

    pub(crate) fn chosen(&self, screen: Screen) -> Vec<EntryId> {
        match screen {
            Screen::EntryPage(entry) => vec![entry.id.clone()],
            Screen::Tree if self.marks.is_empty() => self
                .current()
                .map(|entry| entry.id.clone())
                .into_iter()
                .collect(),
            Screen::Tree => self.marks.iter().cloned().collect(),
        }
    }

    pub(crate) fn newer(&self, entry: &Entry) -> Option<ReleaseFile> {
        let release = self.info(entry)?.newer.clone()?;

        (entry.version.as_deref() != Some(release.version_number.as_str())).then_some(release)
    }

    pub(crate) fn updatable(&self) -> Vec<EntryId> {
        Entry::walk(&self.entries)
            .filter(|entry| self.document.actions(entry).update && self.newer(entry).is_some())
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn update_all(&mut self) {
        let ids = self.updatable();
        self.update_entries(ids);
    }

    pub(crate) fn is_choosing_the_pack(&self) -> bool {
        self.marks.is_empty()
            && self
                .current()
                .is_some_and(|entry| self.is_the_pack(&entry.id))
    }

    pub(crate) fn chosen_to_update(&self, screen: Screen) -> Vec<EntryId> {
        let mut updatable = self.updatable();
        let is_about_the_pack = match screen {
            Screen::Tree => self.is_choosing_the_pack(),
            Screen::EntryPage(entry) => self.is_the_pack(&entry.id),
        };
        if !is_about_the_pack {
            let chosen = self.chosen(screen);
            updatable.retain(|id| chosen.contains(id));
        }

        updatable
    }

    pub(crate) fn update(&mut self, screen: Screen) {
        self.update_entries(self.chosen_to_update(screen));
    }

    pub(crate) fn update_entries(&mut self, ids: Vec<EntryId>) {
        let updates: Vec<(EntryId, ReleaseFile)> = ids
            .into_iter()
            .filter_map(|id| {
                let entry = Entry::find(&self.entries, &id)?;
                let update = self.document.actions(entry).update;
                let release = self.newer(entry).filter(|_| update)?;

                Some((id, release))
            })
            .collect();

        if updates.is_empty() {
            self.say(Icon::Newer, "nothing newer");
            return;
        }
        let edits = updates
            .into_iter()
            .map(|(id, release)| Edit::SetVersion { id, release });
        self.notice = None;
        let changed = self.edit_all(edits);
        if self.notice.is_none() {
            self.say(Icon::Update, &changed.to_string());
        }
    }

    pub(crate) fn edit_all(&mut self, edits: impl IntoIterator<Item = Edit>) -> usize {
        let before = self.document.duplicate();
        let mut applied = 0;

        for edit in edits {
            match self.document.apply(&edit) {
                Ok(_) => applied += 1,
                Err(error) => self.complain(error),
            }
        }
        if self.differs_from(before.as_ref()) {
            self.remember(before);
            self.reread();
        }

        applied
    }

    pub(crate) fn chosen_with_a_side(&self, screen: Screen) -> Vec<Entry> {
        self.chosen(screen)
            .iter()
            .filter_map(|id| Entry::find(&self.entries, id))
            .filter(|entry| self.document.actions(entry).set_side)
            .cloned()
            .collect()
    }

    pub(crate) fn remove(&mut self, screen: Screen) {
        if let Screen::EntryPage(entry) = screen {
            if !self.document.actions(entry).remove {
                return;
            }
            self.back();
        }
        self.remove_entries(self.chosen(screen));
    }

    fn remove_entries(&mut self, mut ids: Vec<EntryId>) {
        ids.sort_by_key(|id| std::cmp::Reverse(sort_key(id)));
        let took_more = match ids.as_slice() {
            [only] => Entry::find(&self.entries, only).and_then(|entry| {
                let inside = contents_summary(entry)?;

                Some(format!("deleted {} with {inside}", self.title(entry)))
            }),
            _ => None,
        };
        self.notice = None;
        self.edit_all(ids.into_iter().map(|id| Edit::Remove { id }));
        if let (Some(text), None) = (took_more, &self.notice) {
            self.say(Icon::Done, &text);
        }
    }

    pub(crate) fn save(&mut self, then: Option<AfterSaving>) {
        if self.busy.is_some() {
            return;
        }
        if !self.is_unsaved() {
            self.say(Icon::Done, "nothing to save");
            return;
        }
        self.after_saving = then;
        self.busy = Some("preparing");
        self.commands.push(WorkerRequest::Save(SaveCommand::Plan {
            file: self.file.clone(),
            document: self.document.duplicate(),
        }));
    }

    pub(crate) fn confirm_save(&mut self) {
        if !matches!(self.page(), Page::Diff { .. }) {
            return;
        }
        if let Some(Page::Diff { plan, .. }) = self.pages.pop() {
            self.busy = Some(SAVING);
            self.lock_problem = plan.lock_problem.clone();
            self.commands.push(WorkerRequest::Save(SaveCommand::Write {
                file: self.file.clone(),
                plan,
            }));
        }
    }
}

fn without_disk(entries: &[Entry]) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| !entry.is_on_disk())
        .map(|entry| Entry {
            children: without_disk(&entry.children),
            ..entry.clone()
        })
        .collect()
}

pub(crate) fn same_folders(
    old: &[Entry],
    new: &[Entry],
    ids: &HashSet<EntryId>,
) -> HashSet<EntryId> {
    let mut names = Vec::new();
    name_paths(old, &[], Entry::holds_entries, &mut names);
    let wanted: Vec<&Vec<String>> = names
        .iter()
        .filter(|(id, _)| ids.contains(id))
        .map(|(_, path)| path)
        .collect();
    let mut now = Vec::new();
    name_paths(new, &[], Entry::holds_entries, &mut now);

    now.into_iter()
        .filter(|(_, path)| wanted.contains(&path))
        .map(|(id, _)| id)
        .collect()
}

pub(crate) fn same_entry(old: &[Entry], new: &[Entry], id: &EntryId) -> Option<EntryId> {
    let mut before = Vec::new();
    name_paths(old, &[], |_| true, &mut before);
    let (_, wanted) = before.into_iter().find(|(found, _)| found == id)?;
    let mut now = Vec::new();
    name_paths(new, &[], |_| true, &mut now);

    now.into_iter()
        .find(|(_, path)| *path == wanted)
        .map(|(found, _)| found)
}

pub(crate) fn name_paths(
    entries: &[Entry],
    parent: &[String],
    is_wanted: fn(&Entry) -> bool,
    found: &mut Vec<(EntryId, Vec<String>)>,
) {
    let mut seen = HashMap::new();

    for entry in entries.iter().filter(|entry| is_wanted(entry)) {
        let nth = seen.entry(&entry.name).or_insert(0);
        let mut path = parent.to_vec();
        path.push(format!("{}#{nth}", entry.name));
        *nth += 1;
        name_paths(&entry.children, &path, is_wanted, found);
        found.push((entry.id.clone(), path));
    }
}

fn sort_key(id: &EntryId) -> Vec<(usize, String)> {
    id.0.split('/')
        .map(|part| (part.parse().unwrap_or_default(), part.to_owned()))
        .collect()
}

pub(crate) fn problem_line(pack: &KdlPack, problem: &DecodeError) -> String {
    format!("line {}: {}", pack.line_of(problem), problem.message)
}
