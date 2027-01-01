use std::path::Path;

use mcman_edit::{Entry, Item, Listing};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{
    addons::{download::DownloadAddon, modrinth::ModrinthAddon, AddonSource},
    lockfile::{lockfile_path, LockedAddon, LockedTarget, Lockfile},
    package::source::PinnedInput,
};
use mcman_resolve::{
    locking::{LockKey, LockedLines},
    project::Project,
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
    let Some(lockfile) = Lockfile::parse(&path.to_string_lossy(), &text)? else {
        return Ok(LockedVersions::default());
    };
    let text = std::fs::read_to_string(manifest).into_diagnostic()?;
    let project = Project::from_text(manifest.to_owned(), text)?;
    let locked = LockedLines::of(&lockfile);
    let targets = project.flat.targets.iter();

    Ok(LockedVersions {
        targets: targets.map(|target| locked.target(target)).collect(),
    })
}

impl LockedVersions {
    pub fn fill(&self, entries: &mut [Entry]) {
        for entry in entries {
            self.fill(&mut entry.children);
            self.fill_row(entry);
        }
    }

    fn found_for<'a>(&'a self, entry: &Entry, written: &AddonSource) -> Vec<&'a LockedAddon> {
        let reached = entry.group_header.as_deref();

        let line = written.line();

        self.targets
            .iter()
            .filter(|target| {
                reached.is_none_or(|here| here.targets.iter().any(|it| it.name == target.name))
            })
            .filter_map(|target| {
                target
                    .addons
                    .iter()
                    .find(|locked| is_in(locked, &entry.folder) && locked.line == line)
            })
            .collect()
    }

    fn agreed_on(&self, entry: &Entry) -> Option<&LockedAddon> {
        let written = entry.addon_item()?.listing.addon()?;
        let found = self.found_for(entry, written);
        let &locked = found.first()?;
        let download = modrinth_download(locked);
        let agree = found
            .iter()
            .all(|other| other.resolved == locked.resolved && modrinth_download(other) == download);

        agree.then_some(locked)
    }

    fn fill_row(&self, entry: &mut Entry) {
        let Some(locked) = self.agreed_on(entry) else {
            return;
        };
        let Item::Addon(addon) = &mut entry.item else {
            return;
        };
        let written = entry.version.take();
        entry.version = written.or_else(|| version_of(&locked.resolved));
        let Some(download) = modrinth_download(locked) else {
            addon.locked = Some(locked.resolved.clone());
            return;
        };
        if let Listing::Addon(AddonSource::Modrinth(written)) = &addon.listing {
            addon.locked = Some(AddonSource::Modrinth(ModrinthAddon {
                version: version_id_of(download).or_else(|| version_of(&locked.resolved)),
                ..written.clone()
            }));
            let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
            addon.sha512 = sha512.map(str::to_owned);
        }
    }

    pub fn details(&self, entry: &Entry) -> Vec<(&'static str, String)> {
        let locked = self.agreed_on(entry);
        let Some(download) = locked.and_then(modrinth_download) else {
            return Vec::new();
        };
        let mut details = vec![("file", download.path.to_string())];
        if let Some(hash) = download.checksum(ChecksumAlgorithm::Sha512) {
            details.push(("hash", format!("sha512 {hash}")));
        }

        details
    }
}

fn is_in(locked: &LockedAddon, folder: &str) -> bool {
    let directory = locked.directory.to_string();

    directory == folder || (directory == "." && folder.is_empty())
}

fn inputs(locked: &LockedAddon) -> impl Iterator<Item = &PinnedInput> {
    locked.packages.iter().flat_map(|package| &package.inputs)
}

fn modrinth_download(locked: &LockedAddon) -> Option<&DownloadAddon> {
    if !matches!(locked.resolved, AddonSource::Modrinth(_)) {
        return None;
    }

    inputs(locked).find_map(|input| match input {
        PinnedInput::Download(download) => Some(download),
        _ => None,
    })
}

fn version_id_of(download: &DownloadAddon) -> Option<String> {
    ModrinthAddon::of_file_url(&download.url)?.version
}
