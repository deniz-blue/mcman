use std::{path::Path, sync::Arc};

use mcman_edit::{entry_name, Entry, Listing, PackHeader, Row};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlRead;
use mcman_model::{
    addons::AddonSource,
    lockfile::{lockfile_path, LockedAddon, LockedTarget, Lockfile},
    package::source::{download::Download, PinnedInput},
    satisfies::exact_version,
};
use miette::{IntoDiagnostic, Result};

use crate::additions::version_of;

#[derive(Default)]
pub struct LockedVersions {
    targets: Vec<LockedTarget>,
}

pub fn locked_versions(manifest: &Path) -> Result<LockedVersions> {
    let path = lockfile_path(manifest);
    if !path.is_file() {
        return Ok(LockedVersions::default());
    }
    let text = std::fs::read_to_string(&path).into_diagnostic()?;
    let targets = Lockfile::parse_from_str(&path.to_string_lossy(), &text)?.targets;

    Ok(LockedVersions { targets })
}

impl LockedVersions {
    pub fn fill(&self, entries: &mut [Entry]) {
        self.fill_under(entries, None);
    }

    fn fill_under(&self, entries: &mut [Entry], above: Option<&Arc<PackHeader>>) {
        for entry in entries {
            let here = entry.group_header().or(above).cloned();
            self.fill_under(&mut entry.children, here.as_ref());
            self.fill_row(entry, here.as_deref());
        }
    }

    fn found_for<'a>(
        &'a self,
        entry: &Entry,
        written: &AddonSource,
        reached: Option<&PackHeader>,
    ) -> Vec<&'a LockedAddon> {
        self.targets
            .iter()
            .filter(|target| {
                reached.is_none_or(|here| here.targets.iter().any(|it| it.name == target.name))
            })
            .filter_map(|target| {
                target.addons.iter().find(|locked| {
                    is_in(locked, &entry.folder) && is_the_same_project(&locked.resolved, written)
                })
            })
            .collect()
    }

    fn fill_row(&self, entry: &mut Entry, reached: Option<&PackHeader>) {
        let Some(written) = entry.addon() else {
            return;
        };
        let found = self.found_for(entry, written, reached);
        let Some(&locked) = found.first() else {
            return;
        };
        let pinned = at_the_locked_commit(locked);
        let download = modrinth_download(locked);
        let agree = found.iter().all(|other| {
            at_the_locked_commit(other) == pinned && modrinth_download(other) == download
        });
        let origin = download.and_then(|download| download.modrinth.as_ref());
        let is_pinned_to_it = exact_version(written.version()).is_none_or(|pin| {
            locked.resolved.version() == Some(pin)
                || origin.is_some_and(|origin| origin.version_id == pin)
        });
        if !agree || !is_pinned_to_it {
            return;
        }

        let Row::Addon(row) = &mut entry.row else {
            return;
        };
        if let Some(version) = version_of(&locked.resolved) {
            if row.version.number().is_none() {
                row.version = row.version.clone().with_number(version);
            }
        }
        let (Some(download), Some(origin)) = (download, origin) else {
            row.listing = Listing::Addon(pinned);
            return;
        };
        let sha512 = download.checksums.get(ChecksumAlgorithm::Sha512);
        row.details.push(("file", download.path.to_string()));
        if let Some(hash) = sha512 {
            row.details.push(("hash", format!("sha512 {hash}")));
        }
        if let Listing::Addon(AddonSource::Modrinth(addon)) = &mut row.listing {
            addon.version = Some(origin.version_id.clone());
            row.sha512 = sha512.map(str::to_owned);
        }
    }
}

fn is_in(locked: &LockedAddon, folder: &str) -> bool {
    let directory = locked.directory.to_string();

    directory == folder || (directory == "." && folder.is_empty())
}

fn is_the_same_project(locked: &AddonSource, written: &AddonSource) -> bool {
    match (locked, written) {
        (AddonSource::Modrinth(locked), AddonSource::Modrinth(written)) => {
            locked.id == written.id && locked.loader == written.loader
        }
        _ => locked.kind() == written.kind() && entry_name(locked) == entry_name(written),
    }
}

fn inputs(locked: &LockedAddon) -> impl Iterator<Item = &PinnedInput> {
    locked.packages.iter().flat_map(|package| &package.inputs)
}

fn modrinth_download(locked: &LockedAddon) -> Option<&Download> {
    inputs(locked).find_map(|input| match input {
        PinnedInput::Download(download) if download.modrinth.is_some() => Some(download),
        _ => None,
    })
}

fn at_the_locked_commit(locked: &LockedAddon) -> AddonSource {
    let mut resolved = locked.resolved.clone();
    let commit = inputs(locked).find_map(|input| match input {
        PinnedInput::Git(git) => Some(git.commit.clone()),
        _ => None,
    });
    if let AddonSource::Git(git) = &mut resolved {
        git.rev = git.rev.take().or(commit);
    }

    resolved
}
