use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use mcman_edit::{Entry, EntryId, Item, OnDisk, PackHeader};
use mcman_io::fs::{count_files_under, GIT_DIRECTORY};
use mcman_model::addons::AddonKind;
use miette::Report;

use crate::{
    app::App,
    file_preview::PreviewedFile,
    folder_listing::{file_size, list_folder},
    worker::message,
};

#[derive(Default)]
pub struct Disk {
    listings: HashMap<PathBuf, Option<Result<Vec<OnDisk>, String>>>,
    counts: HashMap<PathBuf, Option<Result<usize, String>>>,
    sizes: HashMap<PathBuf, Option<Result<u64, String>>>,
    opened: HashSet<EntryId>,
}

impl Disk {
    pub(crate) fn counted(&mut self, folder: PathBuf, count: Result<usize, String>) {
        self.counts.insert(folder, Some(count));
    }

    pub(crate) fn forget_size_of(&mut self, file: &Path) {
        self.sizes.remove(file);
    }

    pub fn count_of(&self, folder: &Path) -> Option<&Result<usize, String>> {
        self.counts.get(folder)?.as_ref()
    }

    pub(crate) fn fail_the_unfinished_reads(&mut self, problem: &str) {
        fail_the_unfinished(&mut self.listings, problem);
        fail_the_unfinished(&mut self.counts, problem);
        fail_the_unfinished(&mut self.sizes, problem);
    }

    pub fn forget_what_was_read(&mut self) {
        self.listings.clear();
        self.counts.clear();
        self.sizes.clear();
    }

    pub fn problem_listing(&self, folder: &Path) -> Option<&str> {
        match self.listings.get(folder)? {
            Some(Err(problem)) => Some(problem),
            _ => None,
        }
    }
}

fn fail_the_unfinished<T>(reads: &mut HashMap<PathBuf, Option<Result<T, String>>>, problem: &str) {
    for read in reads.values_mut() {
        read.get_or_insert_with(|| Err(problem.to_owned()));
    }
}

pub fn readable_size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1_000.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
    }
}

pub(crate) fn path_of(entry: &Entry) -> Option<PathBuf> {
    entry.on_disk.as_ref().map(|found| found.path().to_owned())
}

impl App {
    pub(crate) fn regraft(&mut self, mut entries: Vec<Entry>) {
        let mut seen = HashMap::new();
        self.graft(&mut entries, &mut seen);
        self.pack.entries = entries;
    }

    pub(crate) fn redraw_disk(&mut self) {
        self.keeping_the_selected_entry(|app| {
            let entries = app.read_entries();
            app.regraft(entries);
        });
    }

    pub(crate) fn keeping_the_selected_entry(&mut self, rebuild_rows: impl FnOnce(&mut Self)) {
        let selected = self.tree.current(&self.pack).map(|entry| entry.id.clone());
        rebuild_rows(self);
        let cursor = {
            let rows = self.tree.rows(&self.pack);
            selected
                .and_then(|id| rows.iter().position(|row| row.entry.id == id))
                .unwrap_or_else(|| self.tree.cursor.min(rows.len().saturating_sub(1)))
        };
        self.tree.cursor = cursor;
    }

    pub(crate) fn set_open(&mut self, id: &EntryId, open: bool) {
        self.set_all_open(std::slice::from_ref(id), open);
    }

    pub(crate) fn set_all_open(&mut self, ids: &[EntryId], open: bool) {
        let mut reads_disk = false;

        for id in ids {
            if open {
                self.tree.folded.remove(id);
                self.pack.disk.opened.insert(id.clone());
            } else {
                self.tree.folded.insert(id.clone());
                self.pack.disk.opened.remove(id);
            }
            let entry = Entry::find(&self.pack.entries, id)
                .filter(|entry| entry.is_copied_folder() || entry.is_a_folder_on_disk());
            if let Some(folder) = entry.and_then(path_of) {
                if open {
                    self.pack.disk.listings.remove(&folder);
                }
                reads_disk = true;
            }
        }
        if reads_disk {
            self.redraw_disk();
        }
    }

    fn listed(&mut self, folder: PathBuf, found: Result<Vec<OnDisk>, String>) {
        self.pack.disk.listings.insert(folder, Some(found));
        self.redraw_disk();
    }

    fn sized(&mut self, file: PathBuf, size: Result<u64, String>) {
        self.pack.disk.sizes.insert(file, Some(size));
        self.redraw_disk();
    }

    pub(crate) fn previewed_file(&self, entry: &Entry) -> Option<PreviewedFile> {
        let path = path_of(entry)?;

        Some(match (self.pack.file.archive(), &entry.item) {
            (Some(archive), Item::File) => PreviewedFile::Zipped {
                archive: archive.to_owned(),
                name: entry.id.0.clone(),
            },
            _ => PreviewedFile::OnDisk(path),
        })
    }

    fn graft(&mut self, entries: &mut [Entry], seen: &mut HashMap<PathBuf, usize>) {
        for entry in entries {
            match entry.item {
                Item::File => {
                    let path = self.pack.file.contents_root().join(&entry.id.0);
                    entry.on_disk = Some(OnDisk::File { path, size: None });
                }
                Item::Addon(_) if entry.is_copied_folder() => {
                    let folder = self.pack.root().join(&entry.name);
                    entry.on_disk = Some(OnDisk::Folder(folder.clone()));
                    self.graft_copied_folder(entry, &folder, seen);
                }
                Item::Addon(_) if entry.addon_kind() == Some(AddonKind::File) => {
                    let path = self.pack.root().join(&entry.name);
                    let size = self.size_of(&path);
                    entry.on_disk = Some(OnDisk::File { path, size });
                }
                Item::Pack
                | Item::Line(_)
                | Item::Select(_)
                | Item::Addon(_)
                | Item::Folder
                | Item::OnDisk
                | Item::AsWritten(_) => self.graft(&mut entry.children, seen),
            }
        }
    }

    fn size_of(&mut self, file: &Path) -> Option<Result<u64, String>> {
        if let Some(size) = self.pack.disk.sizes.get(file) {
            return size.clone();
        }
        self.pack.disk.sizes.insert(file.to_owned(), None);
        let (wanted, file) = (file.to_owned(), file.to_owned());
        self.jobs.ask_blocking_then(
            move || file_size(&wanted),
            |app, size| app.sized(file, size),
        );

        None
    }

    fn graft_copied_folder(
        &mut self,
        entry: &mut Entry,
        folder: &Path,
        seen: &mut HashMap<PathBuf, usize>,
    ) {
        if !self.pack.disk.counts.contains_key(folder) {
            self.pack.disk.counts.insert(folder.to_owned(), None);
            let (wanted, folder) = (folder.to_owned(), folder.to_owned());
            self.jobs.ask_blocking_then(
                move || count_files_under(&wanted, &[GIT_DIRECTORY]),
                |app, counted| {
                    let counted = counted.map_err(|error| message(Report::from(error)));
                    app.pack.disk.counted(folder, counted);
                },
            );
        }
        if !self.tree.folded.contains(&entry.id) {
            entry.children = self.on_disk(folder, &entry.folder, entry.group_header.as_ref(), seen);
        }
    }

    fn on_disk(
        &mut self,
        folder: &Path,
        installs_into: &str,
        group_header: Option<&Arc<PackHeader>>,
        seen: &mut HashMap<PathBuf, usize>,
    ) -> Vec<Entry> {
        let Some(listing) = self.pack.disk.listings.get(folder) else {
            self.pack.disk.listings.insert(folder.to_owned(), None);
            let (wanted, folder) = (folder.to_owned(), folder.to_owned());
            self.jobs.ask_blocking_then(
                move || list_folder(&wanted).map_err(message),
                |app, found| app.listed(folder, found),
            );
            return Vec::new();
        };
        let Some(Ok(found)) = listing.clone() else {
            return Vec::new();
        };

        found
            .into_iter()
            .map(|found| {
                let path = found.path().to_owned();
                let nth = seen.entry(path.clone()).or_default();
                let id = EntryId(format!("disk:{nth}:{}", path.display()));
                *nth += 1;
                let is_folder = matches!(found, OnDisk::Folder(_));
                let mut entry = Entry::new(id, found.name(), Item::OnDisk);
                entry.on_disk = Some(found);
                entry.group_header = group_header.cloned();
                installs_into.clone_into(&mut entry.folder);

                if is_folder {
                    if self.pack.disk.opened.contains(&entry.id) {
                        self.tree.folded.remove(&entry.id);
                        let inside = match installs_into {
                            "" => entry.name.clone(),
                            above => format!("{above}/{}", entry.name),
                        };
                        entry.children = self.on_disk(&path, &inside, group_header, seen);
                    } else {
                        self.tree.folded.insert(entry.id.clone());
                    }
                }

                entry
            })
            .collect()
    }
}
