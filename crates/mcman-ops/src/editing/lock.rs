use std::{collections::HashMap, path::Path};

use mcman_edit::{entry_name, Entry, EntrySource, ModrinthRef, PackHeader};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlRead;
use mcman_model::{
    addons::{version_request::VersionRequest, AddonSource},
    lockfile::{lockfile_path, LockedAddon, LockedTarget, Lockfile},
    package::source::PinnedInput,
};
use miette::{IntoDiagnostic, Result};

use crate::editing::additions::version_of;

type Key = (String, String, Option<String>);

#[derive(PartialEq)]
struct LockedVersion {
    number: Option<String>,
    version_id: String,
    sha512: Option<String>,
    file_name: String,
}

type Named = (String, &'static str, String);

#[derive(Default)]
struct LockedInTarget {
    modrinth: HashMap<Key, LockedVersion>,
    others: HashMap<Named, AddonSource>,
}

impl LockedInTarget {
    fn of(target: &LockedTarget) -> Self {
        Self {
            modrinth: target.addons.iter().filter_map(locked).collect(),
            others: target.addons.iter().map(locked_by_name).collect(),
        }
    }
}

#[derive(Default)]
pub struct LockedVersions {
    targets: HashMap<String, LockedInTarget>,
}

pub fn locked_versions(manifest: &Path) -> Result<LockedVersions> {
    let path = lockfile_path(manifest);
    if !path.is_file() {
        return Ok(LockedVersions::default());
    }
    let text = std::fs::read_to_string(&path).into_diagnostic()?;
    let lockfile = Lockfile::parse_from_str(&path.to_string_lossy(), &text)?;
    let targets = lockfile
        .targets
        .iter()
        .map(|target| (target.name.clone(), LockedInTarget::of(target)))
        .collect();

    Ok(LockedVersions { targets })
}

fn locked_by_name(addon: &LockedAddon) -> (Named, AddonSource) {
    let folder = root_as_empty(&addon.directory.to_string());
    let source = addon.resolved.kind().type_name();
    let name = entry_name(&addon.resolved);

    ((folder, source, name), at_the_locked_commit(addon))
}

fn at_the_locked_commit(addon: &LockedAddon) -> AddonSource {
    let mut resolved = addon.resolved.clone();
    let commit = addon
        .packages
        .iter()
        .flat_map(|package| &package.inputs)
        .find_map(|input| match input {
            PinnedInput::Git(git) => Some(git.commit.clone()),
            _ => None,
        });
    if let AddonSource::Git(git) = &mut resolved {
        git.rev = git.rev.take().or(commit);
    }

    resolved
}

fn root_as_empty(path: &str) -> String {
    match path {
        "." => String::new(),
        path => path.to_owned(),
    }
}

fn locked(addon: &LockedAddon) -> Option<(Key, LockedVersion)> {
    let AddonSource::Modrinth(modrinth) = &addon.resolved else {
        return None;
    };
    let download = addon
        .packages
        .iter()
        .flat_map(|package| &package.inputs)
        .find_map(|input| match input {
            PinnedInput::Download(download) if download.modrinth.is_some() => Some(download),
            _ => None,
        })?;
    let origin = download.modrinth.as_ref()?;
    let key = (
        root_as_empty(&addon.directory.to_string()),
        modrinth.id.clone(),
        modrinth.loader.clone(),
    );
    let version = LockedVersion {
        number: modrinth.version.clone(),
        version_id: origin.version_id.clone(),
        sha512: download
            .checksums
            .get(ChecksumAlgorithm::Sha512)
            .map(str::to_owned),
        file_name: download.path.to_string(),
    };

    Some((key, version))
}

impl LockedVersions {
    pub fn fill(&self, entries: &mut [Entry]) {
        for entry in entries {
            self.fill(&mut entry.children);

            match entry.modrinth {
                Some(_) => self.fill_modrinth(entry),
                None => self.fill_by_name(entry),
            }
        }
    }

    fn reached_from<'a>(
        &'a self,
        here: Option<&'a PackHeader>,
    ) -> impl Iterator<Item = &'a LockedInTarget> {
        let named = here.into_iter().flat_map(|here| &here.targets);
        let everywhere = here.is_none().then(|| self.targets.values());

        named
            .filter_map(|target| self.targets.get(&target.name))
            .chain(everywhere.into_iter().flatten())
    }

    fn fill_modrinth(&self, entry: &mut Entry) {
        let Some(modrinth) = &entry.modrinth else {
            return;
        };
        let key = (
            entry.folder.clone(),
            modrinth.project.clone(),
            modrinth.loader.clone(),
        );
        let here = entry.header_here.clone();
        let found = self
            .reached_from(here.as_deref())
            .filter_map(|target| target.modrinth.get(&key));
        let Some(locked) = the_same_in_all(found).filter(|locked| locked.matches(entry)) else {
            return;
        };
        let version = entry.version.take().or_else(|| locked.number.clone());
        entry.version = version;
        entry.details.push(("file", locked.file_name.clone()));
        if let Some(hash) = &locked.sha512 {
            entry.details.push(("hash", format!("sha512 {hash}")));
        }
        if let Some(modrinth) = &mut entry.modrinth {
            apply(locked, modrinth);
        }
        if let Some(AddonSource::Modrinth(addon)) = &mut entry.addon {
            addon.version = Some(locked.version_id.clone());
        }
    }

    fn fill_by_name(&self, entry: &mut Entry) {
        let Some(source) = entry.source.map(EntrySource::type_name) else {
            return;
        };
        let key = (entry.folder.clone(), source, entry.name.clone());
        let here = entry.header_here.clone();
        let found: Vec<&AddonSource> = self
            .reached_from(here.as_deref())
            .filter_map(|target| target.others.get(&key))
            .collect();
        let versions = found.iter().filter_map(|locked| version_of(locked));

        if let Some(version) = the_same_in_all(versions) {
            entry.version.get_or_insert(version);
        }
        let locked = the_same_in_all(found.into_iter());
        if let (Some(locked), Some(written)) = (locked, &mut entry.addon) {
            if answers(locked, written) {
                *written = locked.clone();
            }
        }
    }
}

impl LockedVersion {
    fn matches(&self, entry: &Entry) -> bool {
        VersionRequest::of(entry.version.as_deref())
            .exact()
            .is_none_or(|pin| pin == self.version_id || Some(pin) == self.number.as_deref())
    }
}

fn the_same_in_all<T: PartialEq>(mut found: impl Iterator<Item = T>) -> Option<T> {
    let first = found.next()?;

    found.all(|other| other == first).then_some(first)
}

fn answers(locked: &AddonSource, written: &AddonSource) -> bool {
    VersionRequest::of(written.version())
        .exact()
        .is_none_or(|pin| locked.version() == Some(pin))
}

fn apply(locked: &LockedVersion, modrinth: &mut ModrinthRef) {
    modrinth.version_id = Some(locked.version_id.clone());
    modrinth.sha512 = locked.sha512.clone();
}
