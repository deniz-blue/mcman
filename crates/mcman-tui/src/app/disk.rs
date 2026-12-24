use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use mcman_edit::{Entry, EntryId, EntryKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::DiskItem;

use crate::{app::App, worker::Command};

#[derive(Default)]
pub struct Disk {
    listings: HashMap<PathBuf, Option<Result<Vec<DiskItem>, String>>>,
    counts: HashMap<PathBuf, Option<Result<usize, String>>>,
    opened: HashSet<EntryId>,
}

impl Disk {
    pub fn count_of(&self, folder: &Path) -> Option<&Result<usize, String>> {
        self.counts.get(folder)?.as_ref()
    }

    pub fn forget_what_was_read(&mut self) {
        self.listings.clear();
        self.counts.clear();
    }

    pub fn problem_listing(&self, folder: &Path) -> Option<&str> {
        match self.listings.get(folder)? {
            Some(Err(problem)) => Some(problem),
            _ => None,
        }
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
    entry
        .details
        .iter()
        .find(|(label, _)| *label == "on disk")
        .map(|(_, path)| PathBuf::from(path))
}

impl App {
    pub(crate) fn regraft(&mut self, mut entries: Vec<Entry>) {
        let mut seen = HashMap::new();
        self.graft(&mut entries, &mut seen);
        self.entries = entries;
    }

    pub(crate) fn redraw_disk(&mut self) {
        let entries = self.read_entries();
        self.regraft(entries);
        let rows = self.rows().len();
        self.cursor = self.cursor.min(rows.saturating_sub(1));
    }

    pub(crate) fn set_open(&mut self, id: &EntryId, open: bool) {
        self.set_all_open(std::slice::from_ref(id), open);
    }

    pub(crate) fn set_all_open(&mut self, ids: &[EntryId], open: bool) {
        let mut reads_disk = false;

        for id in ids {
            match open {
                true => {
                    self.folded.remove(id);
                    self.disk.opened.insert(id.clone());
                }
                false => {
                    self.folded.insert(id.clone());
                    self.disk.opened.remove(id);
                }
            }
            let entry = Entry::find(&self.entries, id).filter(|entry| {
                matches!(
                    entry.kind,
                    EntryKind::CopiedFolder | EntryKind::OnDiskFolder
                )
            });
            if let Some(folder) = entry.as_ref().and_then(path_of) {
                if open {
                    self.disk.listings.remove(&folder);
                }
                reads_disk = true;
            }
        }
        if reads_disk {
            self.redraw_disk();
        }
    }

    pub(crate) fn listed(&mut self, folder: PathBuf, items: Result<Vec<DiskItem>, String>) {
        self.disk.listings.insert(folder, Some(items));
        self.redraw_disk();
    }

    pub(crate) fn counted(&mut self, folder: PathBuf, count: Result<usize, String>) {
        self.disk.counts.insert(folder, Some(count));
    }

    fn graft(&mut self, entries: &mut [Entry], seen: &mut HashMap<PathBuf, usize>) {
        for entry in entries {
            match (entry.kind, entry.addon_kind()) {
                (EntryKind::CopiedFolder, _) => self.graft_copied_folder(entry, seen),
                (EntryKind::Addon, Some(AddonKind::File)) => self.describe_file(entry),
                (EntryKind::File, _) => {
                    let path = self.root().join(&entry.id.0);
                    entry.details.push(("on disk", path.display().to_string()));
                }
                _ => self.graft(&mut entry.children, seen),
            }
        }
    }

    fn describe_file(&self, entry: &mut Entry) {
        let path = self.root().join(&entry.name);
        let found = std::fs::metadata(&path);
        entry.details.push(("on disk", path.display().to_string()));
        match found {
            Ok(found) => entry.details.push(("size", readable_size(found.len()))),
            Err(error) => entry.details.push(("problem", error.to_string())),
        }
    }

    fn graft_copied_folder(&mut self, entry: &mut Entry, seen: &mut HashMap<PathBuf, usize>) {
        let folder = self.root().join(&entry.name);
        entry
            .details
            .push(("on disk", folder.display().to_string()));

        if !self.disk.counts.contains_key(&folder) {
            self.disk.counts.insert(folder.clone(), None);
            self.commands.push(Command::Count(folder.clone()));
        }
        if !self.folded.contains(&entry.id) {
            entry.children = self.on_disk(&folder, &entry.folder, seen);
        }
    }

    fn on_disk(
        &mut self,
        folder: &Path,
        installs_into: &str,
        seen: &mut HashMap<PathBuf, usize>,
    ) -> Vec<Entry> {
        let Some(listing) = self.disk.listings.get(folder) else {
            self.disk.listings.insert(folder.to_owned(), None);
            self.commands.push(Command::List(folder.to_owned()));
            return Vec::new();
        };
        let Some(Ok(items)) = listing.clone() else {
            return Vec::new();
        };

        items
            .into_iter()
            .map(|item| {
                let nth = seen.entry(item.path.clone()).or_default();
                let id = EntryId(format!("disk:{nth}:{}", item.path.display()));
                *nth += 1;
                let kind = match item.is_folder {
                    true => EntryKind::OnDiskFolder,
                    false => EntryKind::OnDiskFile,
                };
                let mut entry = Entry::new(id, kind, item.name);
                entry.folder = installs_into.to_owned();
                entry
                    .details
                    .push(("on disk", item.path.display().to_string()));

                if !item.is_folder {
                    entry.details.push(("size", readable_size(item.size)));
                } else if self.disk.opened.contains(&entry.id) {
                    self.folded.remove(&entry.id);
                    let inside = match installs_into {
                        "" => entry.name.clone(),
                        above => format!("{above}/{}", entry.name),
                    };
                    entry.children = self.on_disk(&item.path, &inside, seen);
                } else {
                    self.folded.insert(entry.id.clone());
                }

                entry
            })
            .collect()
    }
}
