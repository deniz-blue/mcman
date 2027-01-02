use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonSource},
    flat::FlatTarget,
    platform::Platform,
    target::ResolvedTarget,
};
use mcman_store::StoredObject;
use miette::Result;

use crate::pull::{folder::addon_folder, identify::OnModrinth};
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    declared::{declared_entries, DeclaredEntry},
    identified::AddonDownload,
    package_cache::CachedPackages,
};

pub struct NextBuild<'a> {
    pub files: BTreeMap<RelativePath, BuildFile>,
    pub platforms: &'a [Platform],
    entries: Vec<DeclaredEntry<'a>>,
}

pub struct BuildFile {
    pub content: StoredObject,
    pub modrinth_project: Option<String>,
    pub overwrite: Option<bool>,
    entry: Option<usize>,
}

impl<'a> NextBuild<'a> {
    pub fn of(
        flat: &'a FlatTarget,
        locked: &'a ResolvedTarget,
        cached: &CachedPackages,
    ) -> Result<Self> {
        let entries = declared_entries(flat, locked);
        let files = TargetFile::of_target(flat.target.kind, locked, cached)?
            .into_iter()
            .map(|file| {
                let content = file.cached_at_path()?.object;
                let installed = BuildFile {
                    content,
                    entry: holder_of(&entries, &file),
                    modrinth_project: file.addon_download().and_then(modrinth_project),
                    overwrite: file.meta.overwrite,
                };

                Ok((file.path, installed))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;

        Ok(Self {
            files,
            platforms: &locked.platforms,
            entries,
        })
    }

    pub fn entry_of(&self, file: &RelativePath) -> Option<&DeclaredEntry<'a>> {
        self.entries.get(self.files.get(file)?.entry?)
    }

    pub fn is_same_entry(&self, first: &RelativePath, second: &RelativePath) -> bool {
        let entry = |file| self.files.get(file).and_then(|file| file.entry);

        entry(first).is_some_and(|first| entry(second) == Some(first))
    }

    pub fn files_of_same_entry<'b>(
        &'b self,
        file: &'b RelativePath,
    ) -> impl Iterator<Item = &'b RelativePath> {
        self.files
            .keys()
            .filter(move |other| self.is_same_entry(file, other))
    }

    pub fn folder_entry_over(&self, path: &RelativePath) -> Option<&DeclaredEntry<'a>> {
        self.entries
            .iter()
            .rev()
            .filter(|entry| {
                entry.is_a_folder() && path.as_path().starts_with(entry.directory.as_path())
            })
            .max_by_key(|entry| entry.directory.as_path().components().count())
    }

    pub fn installed_as(
        &self,
        path: &RelativePath,
        found: Option<&OnModrinth>,
    ) -> Option<&RelativePath> {
        if let Some((installed, _)) = self.files.get_key_value(path) {
            return Some(installed);
        }
        let project = &found?.project.id.0;

        self.files
            .iter()
            .filter(|(installed, _)| addon_folder(installed) == addon_folder(path))
            .find(|(_, file)| file.modrinth_project.as_ref() == Some(project))
            .map(|(installed, _)| installed)
    }
}

fn modrinth_project(file: AddonDownload<'_>) -> Option<String> {
    let AddonSource::Modrinth(declared) = file.addon else {
        return None;
    };
    let exact = ModrinthAddon::of_file_url(&file.download.url);

    Some(exact.map_or_else(|| declared.id.clone(), |exact| exact.id))
}

fn holder_of(declared: &[DeclaredEntry<'_>], file: &TargetFile) -> Option<usize> {
    declared
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.label == file.declared_by
                && file.path.as_path().starts_with(entry.directory.as_path())
        })
        .max_by_key(|(_, entry)| entry.directory.as_path().components().count())
        .map(|(index, _)| index)
}
