use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::AddonSource,
    lockfile::LockedTarget,
    package::{folder::PinnedFile, source::PinnedInput, ResolvedPackage},
};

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
    locked: PinnedFile,
}

impl Compared for OwnFile {
    type Change = FileChange;

    fn all_in(target: &LockedTarget) -> Vec<Self> {
        let added_by_hand = target
            .addons
            .iter()
            .filter(|addon| {
                matches!(
                    addon.resolved,
                    AddonSource::File(_) | AddonSource::Folder(_)
                )
            })
            .flat_map(|addon| files_of(&addon.directory, &addon.packages));
        let included = target
            .includes
            .iter()
            .flat_map(|include| files_of(&include.directory, &include.packages));

        added_by_hand.chain(included).collect()
    }

    fn changes(before: Vec<Self>, after: Vec<Self>) -> Vec<FileChange> {
        let by_path = |files: Vec<OwnFile>| -> BTreeMap<RelativePath, PinnedFile> {
            files
                .into_iter()
                .map(|file| (file.path, file.locked))
                .collect()
        };
        let mut removed = by_path(before);
        let mut changes = Vec::new();

        for (path, new) in by_path(after) {
            match removed.remove(&path) {
                None => changes.push(FileChange::Added(path)),
                Some(old) if old.checksums != new.checksums || old.executable != new.executable => {
                    changes.push(FileChange::Changed(path));
                }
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

fn files_of<'a>(
    directory: &'a RelativePath,
    packages: &'a [ResolvedPackage],
) -> impl Iterator<Item = OwnFile> + 'a {
    packages
        .iter()
        .flat_map(|package| &package.inputs)
        .filter_map(|input| match input {
            PinnedInput::Folder(folder) => Some(&folder.files),
            PinnedInput::Download(_)
            | PinnedInput::Git(_)
            | PinnedInput::Archive(_)
            | PinnedInput::Text(_) => None,
        })
        .flatten()
        .map(|file| OwnFile {
            path: directory.join(&file.destination),
            locked: file.clone(),
        })
}
