use std::{
    collections::{hash_map::Entry as Slot, HashMap, HashSet},
    path::Path,
};

use mcman_edit::{kdl::KdlPack, Edit, Entry, EntryId, PackDocument, ReleaseFile};
use mcman_kdl::DecodeError;
use mcman_model::addons::{modrinth::ModrinthAddon, AddonMeta};

use crate::{
    app::{
        commands::Screen, contents_summary, looked_up::Lookup, pages::DiffPage, AfterSaving, App,
        Page, PageRow, SideOf, SideSetting, SAVING,
    },
    file_preview::PreviewedFile,
    icons::Icon,
    worker::{DiskRead, SaveCommand, WorkerRequest},
};

impl App {
    pub(crate) fn edited(&mut self, file: &Path, problem: Option<String>) {
        if file == self.pack.file_path() && !self.is_unsaved() {
            self.reload_from_disk();
        }
        self.pack.disk.forget_size_of(file);
        self.redraw_disk();
        let edited = PreviewedFile::OnDisk(file.to_owned());
        let mut is_previewed = false;
        for page in &mut self.pages {
            if let Page::Preview(preview) = page {
                if preview.file == edited {
                    preview.content = None;
                    is_previewed = true;
                }
            }
        }
        if is_previewed {
            self.jobs
                .ask(WorkerRequest::Disk(DiskRead::Preview(edited)));
        }
        if let Some(problem) = problem {
            self.ui.complain(problem);
        }
    }

    pub(crate) fn look_up(&mut self) {
        self.jobs.ask(WorkerRequest::LookUp {
            header: self.pack.header.clone(),
            entries: self.pack.entries.clone(),
        });
    }

    pub(crate) fn identify_files(&mut self) {
        self.pack
            .document
            .identify_files(&self.pack.looked_up.identified);
        let mut hashes = self.pack.document.hashes_to_identify();
        hashes.retain(|hash| self.pack.looked_up.asked_to_identify.insert(hash.clone()));

        if !hashes.is_empty() {
            self.jobs.ask(WorkerRequest::IdentifyFiles(hashes));
        }
    }

    pub(crate) fn files_identified(&mut self, found: HashMap<String, ModrinthAddon>) {
        self.pack.looked_up.identified.extend(found);
        self.pack
            .document
            .identify_files(&self.pack.looked_up.identified);
        for (document, _) in &mut self.pack.history {
            document.identify_files(&self.pack.looked_up.identified);
        }
        self.reread();
    }

    pub(crate) fn edit(&mut self, edit: &Edit) -> Option<EntryId> {
        let before = self.pack.document.duplicate();

        match self.pack.document.apply(edit) {
            Ok(id) => {
                if self.pack.differs_from(before.as_ref()) {
                    self.remember(before);
                }
                self.reread();
                id
            }
            Err(error) => {
                self.ui.complain(error);
                None
            }
        }
    }

    pub(crate) fn remember(&mut self, before: Box<dyn PackDocument>) {
        self.pack.history.push((before, self.tree.cursor));
        self.tree.marks.clear();
    }

    pub(crate) fn read_entries(&self) -> Vec<Entry> {
        let mut entries = self.pack.document.entries();
        self.pack.locked.fill(&mut entries);
        self.sorted(&mut entries);

        entries
    }

    pub(crate) fn reread(&mut self) {
        self.pack.reached_by_targets.get_mut().clear();
        let entries = self.read_entries();
        let written = without_disk(&self.pack.entries);
        self.tree.folded = same_folders(&written, &entries, &self.tree.folded);
        self.regraft(entries);
        self.pack.read_header();
        self.pack.top = self.pack.document.pack_entry();
        self.pack.reread_problems();
        let rows = self.tree.rows(&self.pack).len();
        self.tree.cursor = self.tree.cursor.min(rows.saturating_sub(1));
        self.keep_the_panel_entry_in_the_tree();

        let unknown = self.pack.is_missing_versions();
        if unknown {
            self.look_up();
        }
        self.describe_new_rows();
    }

    pub(crate) fn describe_new_rows(&mut self) {
        let mut new = Vec::new();
        for addon in Entry::walk(&self.pack.entries).filter_map(Entry::addon) {
            if let Slot::Vacant(slot) = self.pack.looked_up.descriptions.entry(addon.project_only())
            {
                slot.insert(None);
                new.push(addon.clone());
            }
        }
        let asked = new
            .iter()
            .map(|addon| (addon.project_only(), Lookup::WithTheRows));
        self.pack.looked_up.lookups.extend(asked);

        if !new.is_empty() {
            self.jobs.ask(WorkerRequest::DescribeRows(new));
        }
    }

    pub(crate) fn undo(&mut self) {
        self.ui.notice = None;
        match self.pack.history.pop() {
            Some((document, cursor)) => {
                self.pack.document = document;
                self.tree.cursor = cursor;
                self.tree.marks.clear();
                self.tree.held = None;
                self.reread();
            }
            None => self.ui.say(Icon::Undo, "nothing to undo"),
        }
    }

    pub(crate) fn chosen(&self, screen: Screen) -> Vec<EntryId> {
        match screen {
            Screen::EntryPage(entry) => vec![entry.id.clone()],
            Screen::Tree if self.tree.marks.is_empty() => self
                .tree
                .current(&self.pack)
                .map(|entry| entry.id.clone())
                .into_iter()
                .collect(),
            Screen::Tree => self.tree.marks.iter().cloned().collect(),
        }
    }

    pub(crate) fn update_all(&mut self) {
        let ids = self.pack.updatable();
        self.update_entries(ids);
    }

    pub(crate) fn is_choosing_the_pack(&self) -> bool {
        self.tree.marks.is_empty()
            && self
                .tree
                .current(&self.pack)
                .is_some_and(|entry| self.pack.is_the_pack(&entry.id))
    }

    pub(crate) fn chosen_to_update(&self, screen: Screen) -> Vec<EntryId> {
        let mut updatable = self.pack.updatable();
        let is_about_the_pack = match screen {
            Screen::Tree => self.is_choosing_the_pack(),
            Screen::EntryPage(entry) => self.pack.is_the_pack(&entry.id),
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
                let entry = Entry::find(&self.pack.entries, &id)?;
                let update = self.pack.document.actions(entry).update;
                let release = self.pack.update_for(entry).filter(|_| update)?.clone();

                Some((id, release))
            })
            .collect();

        if updates.is_empty() {
            self.ui.say(Icon::Newer, "nothing newer");
            return;
        }
        let edits = updates
            .into_iter()
            .map(|(id, release)| Edit::SetVersion { id, release });
        self.ui.notice = None;
        let changed = self.edit_all(edits);
        if self.ui.notice.is_none() {
            self.ui.say(Icon::Update, &changed.to_string());
        }
    }

    pub(crate) fn edit_all(&mut self, edits: impl IntoIterator<Item = Edit>) -> usize {
        let before = self.pack.document.duplicate();
        let mut applied = 0;

        for edit in edits {
            match self.pack.document.apply(&edit) {
                Ok(_) => applied += 1,
                Err(error) => self.ui.complain(error),
            }
        }
        if self.pack.differs_from(before.as_ref()) {
            self.remember(before);
            self.reread();
        }

        applied
    }

    pub(crate) fn pick_side(&mut self, screen: Screen) {
        let targets = self.chosen_with_a_side(screen);
        let Some(first) = targets.first() else {
            return;
        };
        let side = first.meta.side;
        let shared = targets.iter().all(|target| target.meta.side == side);
        let written = shared.then_some(SideSetting(side));
        let ids = targets.into_iter().map(|target| target.id).collect();
        if let Screen::EntryPage(entry) = screen {
            self.select_page_row(entry, |row| {
                matches!(row, PageRow::Side)
                    || matches!(row, PageRow::Field(field) if field.name == AddonMeta::SIDE_PROPERTY)
            });
        }

        self.choose_side(SideOf::Entries(ids), written);
    }

    pub(crate) fn chosen_with_a_side(&self, screen: Screen) -> Vec<Entry> {
        self.chosen(screen)
            .iter()
            .filter_map(|id| Entry::find(&self.pack.entries, id))
            .filter(|entry| self.pack.document.actions(entry).set_side)
            .cloned()
            .collect()
    }

    pub(crate) fn remove(&mut self, screen: Screen) {
        if let Screen::EntryPage(entry) = screen {
            if !self.pack.document.actions(entry).remove {
                return;
            }
            self.back();
        }
        self.remove_entries(self.chosen(screen));
    }

    fn remove_entries(&mut self, mut ids: Vec<EntryId>) {
        ids.sort_by_key(|id| std::cmp::Reverse(sort_key(id)));
        let took_more = match ids.as_slice() {
            [only] => Entry::find(&self.pack.entries, only).and_then(|entry| {
                let inside = contents_summary(entry)?;

                Some(format!(
                    "deleted {} with {inside}",
                    self.pack.looked_up.title(entry)
                ))
            }),
            _ => None,
        };
        self.ui.notice = None;
        self.edit_all(ids.into_iter().map(|id| Edit::Remove { id }));
        if let (Some(text), None) = (took_more, &self.ui.notice) {
            self.ui.say(Icon::Done, &text);
        }
    }

    pub(crate) fn save(&mut self, then: Option<AfterSaving>) {
        if self.jobs.busy.is_some() {
            return;
        }
        if !self.is_unsaved() {
            self.ui.say(Icon::Done, "nothing to save");
            return;
        }
        self.jobs.after_saving = then;
        self.jobs.busy = Some("preparing");
        self.jobs.ask(WorkerRequest::Save(SaveCommand::Plan {
            file: self.pack.file.clone(),
            document: self.pack.document.duplicate(),
        }));
    }

    pub(crate) fn confirm_save(&mut self) {
        if !matches!(self.page(), Some(Page::Diff(_))) {
            return;
        }
        if let Some(Page::Diff(shown)) = self.pages.pop() {
            let DiffPage { plan, .. } = *shown;
            self.jobs.busy = Some(SAVING);
            self.jobs.lock_problem = plan.lock_problem.clone();
            self.jobs.ask(WorkerRequest::Save(SaveCommand::Write {
                file: self.pack.file.clone(),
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

pub(crate) fn name_path(entries: &[Entry], id: &EntryId) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    name_paths(entries, &[], |_| true, &mut paths);

    paths
        .into_iter()
        .find(|(found, _)| found == id)
        .map(|(_, path)| path)
}

pub(crate) fn entry_at_name_path<'a>(entries: &'a [Entry], path: &[String]) -> Option<&'a Entry> {
    let (step, rest) = path.split_first()?;
    let (name, nth) = step.rsplit_once('#')?;
    let entry = entries
        .iter()
        .filter(|entry| entry.name == name)
        .nth(nth.parse().ok()?)?;

    if rest.is_empty() {
        Some(entry)
    } else {
        entry_at_name_path(&entry.children, rest)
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
