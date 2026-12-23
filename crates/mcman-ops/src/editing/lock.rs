use std::{collections::HashMap, path::Path};

use mcman_edit::{Entry, ModrinthRef};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlRead;
use mcman_model::{
    addons::AddonSource,
    lockfile::{lockfile_path, LockedAddon, Lockfile},
    package::source::PinnedInput,
};
use miette::{IntoDiagnostic, Result};

use crate::editing::additions::version_of;

type Key = (String, String, Option<String>);

pub struct LockedVersion {
    number: Option<String>,
    version_id: String,
    sha512: Option<String>,
    file_name: String,
}

type Named = (String, &'static str, String);

#[derive(Default)]
pub struct LockedVersions {
    modrinth: HashMap<Key, LockedVersion>,
    others: HashMap<Named, String>,
}

pub fn locked_versions(manifest: &Path) -> Result<LockedVersions> {
    let path = lockfile_path(manifest);
    if !path.is_file() {
        return Ok(LockedVersions::default());
    }
    let text = std::fs::read_to_string(&path).into_diagnostic()?;
    let lockfile = Lockfile::parse_from_str(&path.to_string_lossy(), &text)?;
    let addons = || lockfile.targets.iter().flat_map(|target| &target.addons);

    Ok(LockedVersions {
        modrinth: addons().filter_map(locked).collect(),
        others: addons().filter_map(locked_by_name).collect(),
    })
}

fn locked_by_name(addon: &LockedAddon) -> Option<(Named, String)> {
    let (source, name) = match &addon.resolved {
        AddonSource::Hangar(addon) => ("hangar", addon.project.clone()),
        AddonSource::GitHub(addon) => ("github", addon.repository.clone()),
        AddonSource::Maven(addon) => ("maven", format!("{}:{}", addon.group, addon.artifact)),
        AddonSource::PaperMc(addon) => ("papermc", addon.project.clone()),
        AddonSource::FabricLoader(_) => ("fabric", "fabric".to_owned()),
        _ => return None,
    };
    let folder = folder_name(&addon.directory.to_string());

    Some(((folder, source, name), version_of(&addon.resolved)?))
}

fn folder_name(path: &str) -> String {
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
        folder_name(&addon.directory.to_string()),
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

            let Some(modrinth) = &mut entry.modrinth else {
                self.fill_by_name(entry);
                continue;
            };
            let key = (
                entry.folder.clone(),
                modrinth.project.clone(),
                modrinth.loader.clone(),
            );
            if let Some(locked) = self.modrinth.get(&key) {
                apply(locked, modrinth);
                entry.version = entry.version.take().or_else(|| locked.number.clone());
                entry.details.push(("file", locked.file_name.clone()));
                if let Some(hash) = &locked.sha512 {
                    entry.details.push(("hash", format!("sha512 {hash}")));
                }
            }
        }
    }
}

impl LockedVersions {
    fn fill_by_name(&self, entry: &mut Entry) {
        let found = self.others.iter().find(|((folder, source, name), _)| {
            *folder == entry.folder && *source == entry.source && *name == entry.name
        });

        if let Some((_, version)) = found {
            entry.version.get_or_insert_with(|| version.clone());
        }
    }
}

fn apply(locked: &LockedVersion, modrinth: &mut ModrinthRef) {
    modrinth.version_id = Some(locked.version_id.clone());
    modrinth.sha512 = locked.sha512.clone();
}
