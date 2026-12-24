use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::AddonSource, flat::FlatTarget, lockfile::LockedTarget,
    package::source::modrinth::ModrinthOrigin,
};
use mcman_store::StoredObject;
use miette::{Result, SourceSpan};

use crate::{
    package_cache::CachedPackages,
    project::{declared_entries, DeclaredEntry, DeclaredSource, Project},
    target_file::TargetFile,
};

pub struct NextBuild {
    pub files: BTreeMap<RelativePath, BuildFile>,
    pub entries: Vec<Entry>,
}

pub struct BuildFile {
    pub content: StoredObject,
    pub entry: Option<usize>,
    pub modrinth: Option<ModrinthOrigin>,
    pub overwrite: Option<bool>,
}

pub struct Entry {
    pub name: String,
    pub span: SourceSpan,
    pub directory: RelativePath,
    pub origin: Origin,
    pub also_reaches: Vec<String>,
}

pub enum Origin {
    Use(AddonSource),
    Include,
    Package,
}

impl NextBuild {
    pub fn of(
        project: &Project,
        flat: &FlatTarget,
        locked: &LockedTarget,
        cached: &CachedPackages,
    ) -> Result<Self> {
        let declared = declared_entries(flat, locked);
        let files = TargetFile::of_target(locked, cached)?
            .into_iter()
            .map(|file| {
                let content = file.cached_at_path()?.object;
                let entry = holder_of(&declared, &file);
                let installed = BuildFile {
                    content,
                    entry,
                    modrinth: file
                        .contents
                        .download()
                        .and_then(|download| download.modrinth.clone()),
                    overwrite: file.overwrite,
                };

                Ok((file.path, installed))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let entries = declared
            .into_iter()
            .map(|declared| Entry {
                also_reaches: other_targets_with(project, flat, declared.span),
                name: declared.name,
                span: declared.span,
                directory: declared.directory,
                origin: match declared.source {
                    DeclaredSource::Use(addon) => Origin::Use(addon.source.clone()),
                    DeclaredSource::Include => Origin::Include,
                    DeclaredSource::Package => Origin::Package,
                },
            })
            .collect();

        Ok(Self { files, entries })
    }

    pub fn entry_of(&self, file: &RelativePath) -> Option<&Entry> {
        self.entries.get(self.files.get(file)?.entry?)
    }

    pub fn files_of_entry(&self, entry: usize) -> impl Iterator<Item = &RelativePath> {
        self.files
            .iter()
            .filter(move |(_, file)| file.entry == Some(entry))
            .map(|(path, _)| path)
    }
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

fn other_targets_with(project: &Project, this: &FlatTarget, span: SourceSpan) -> Vec<String> {
    project
        .flat
        .targets
        .iter()
        .filter(|other| other.target.name != this.target.name)
        .filter(|other| {
            let scope = &other.scope;

            scope.addons().any(|(addon, _)| addon.span == span)
                || scope.includes.iter().any(|include| include.span == span)
                || scope.packages().any(|(package, _)| package.span == span)
        })
        .map(|other| other.target.name.clone())
        .collect()
}
