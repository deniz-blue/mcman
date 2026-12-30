use std::path::PathBuf;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{Addon, AddonKind},
    flat::FlatTarget,
    lockfile::LockedTarget,
    manifest::EntryKind,
};
use miette::SourceSpan;

use crate::resolve::{reuse::EntryName, targets::find_locked};

#[derive(Clone, Debug)]
pub struct WrittenEntry {
    pub name: String,
    pub span: SourceSpan,
}

pub(crate) struct DeclaredEntry<'a> {
    pub written: WrittenEntry,
    pub label: String,
    pub directory: RelativePath,
    pub source: DeclaredSource<'a>,
}

pub(crate) enum DeclaredSource<'a> {
    Use(&'a Addon),
    Include,
    Package,
}

impl DeclaredEntry<'_> {
    pub fn is_a_project_file(&self) -> bool {
        matches!(self.source, DeclaredSource::Use(addon) if addon.source.local_path().is_some())
    }

    pub fn is_a_folder(&self) -> bool {
        matches!(self.source, DeclaredSource::Use(addon) if addon.source.kind() == AddonKind::Folder)
    }

    pub fn project_path_of(&self, installed: &RelativePath) -> Option<PathBuf> {
        let DeclaredSource::Use(addon) = self.source else {
            return None;
        };
        let from = addon.source.local_path()?;
        if !self.is_a_folder() {
            return Some(from.to_path_buf());
        }
        let installed = installed.as_path();
        let inside = installed.strip_prefix(self.directory.as_path());

        Some(from.join(inside.unwrap_or(installed)))
    }
}

pub(crate) fn declared_entries<'a>(
    flat: &'a FlatTarget,
    locked: &LockedTarget,
) -> Vec<DeclaredEntry<'a>> {
    let scope = &flat.scope;
    let addons = scope.addons().filter_map(|(addon, directory)| {
        let held = find_locked(&locked.addons, &addon.value.source, directory)?;

        Some(DeclaredEntry {
            written: WrittenEntry {
                name: addon.value.source.entry_name(),
                span: addon.span,
            },
            label: EntryKind::Use.label(&held.resolved),
            directory: directory.clone(),
            source: DeclaredSource::Use(&addon.value),
        })
    });
    let root = RelativePath::root();
    let includes = scope.includes.iter().filter_map(|include| {
        let held = find_locked(&locked.includes, &include.value, &root)?;

        Some(DeclaredEntry {
            written: WrittenEntry {
                name: include.value.entry_name(),
                span: include.span,
            },
            label: held.resolved.label(),
            directory: root.clone(),
            source: DeclaredSource::Include,
        })
    });
    let packages = scope.packages().map(|(package, directory)| DeclaredEntry {
        written: WrittenEntry {
            name: package.value.name.clone(),
            span: package.span,
        },
        label: EntryKind::Package.label(&package.value.name),
        directory: directory.clone(),
        source: DeclaredSource::Package,
    });

    addons.chain(includes).chain(packages).collect()
}
