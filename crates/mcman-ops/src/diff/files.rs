use std::collections::BTreeMap;

use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_model::{
    manifest::PackFormat,
    target::{DeclaredAs, ResolvedTarget, TargetEntry},
};
use mcman_resolve::identified::IdentifiedFiles;

use crate::diff::Compared;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileChange {
    Added(RelativePath),
    Removed(RelativePath),
    Changed(RelativePath),
}

impl FileChange {
    pub fn path(&self) -> &RelativePath {
        match self {
            Self::Added(path) | Self::Removed(path) | Self::Changed(path) => path,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct OwnFile {
    path: RelativePath,
    checksums: Option<Checksums>,
}

impl Compared for OwnFile {
    type Change = FileChange;

    fn all_in(target: &ResolvedTarget, _: &IdentifiedFiles) -> Vec<Self> {
        target
            .entries
            .iter()
            .filter(|entry| is_of_own_files(entry))
            .flat_map(|entry| {
                entry.contents.output.iter().map(|file| OwnFile {
                    path: entry.directory.join(&file.path),
                    checksums: file.checksums.clone(),
                })
            })
            .collect()
    }

    fn changes(before: Vec<Self>, after: Vec<Self>) -> Vec<FileChange> {
        let by_path = |files: Vec<OwnFile>| -> BTreeMap<RelativePath, Option<Checksums>> {
            files
                .into_iter()
                .map(|file| (file.path, file.checksums))
                .collect()
        };
        let mut removed = by_path(before);
        let mut changes = Vec::new();

        for (path, new) in by_path(after) {
            match removed.remove(&path) {
                None => changes.push(FileChange::Added(path)),
                Some(old) if old != new => changes.push(FileChange::Changed(path)),
                Some(_) => {}
            }
        }

        changes.extend(removed.into_keys().map(FileChange::Removed));

        changes
    }

    fn is_subject_of(&self, change: &FileChange) -> bool {
        self.path == *change.path()
    }
}

/// Local addons, and what a pack brings along as loose files outside a zip.
fn is_of_own_files(entry: &TargetEntry) -> bool {
    match &entry.declared_as {
        DeclaredAs::Use => entry
            .contents
            .addon
            .as_ref()
            .is_some_and(|addon| !addon.is_pinned_by_lockfile()),
        DeclaredAs::Include(include) => {
            !matches!(include.kind(), PackFormat::Mrpack | PackFormat::CurseForge)
                && entry.contents.downloads().next().is_none()
        }
        DeclaredAs::Package(_) => false,
    }
}
