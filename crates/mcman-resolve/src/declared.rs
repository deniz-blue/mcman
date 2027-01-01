use std::path::PathBuf;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{Addon, AddonKind},
    flat::FlatTarget,
    manifest::EntryNodeKind,
    target::{DeclaredAs, ResolvedTarget},
};
use miette::SourceSpan;

use crate::{locking::LockKey, reuse::EntryName};

#[derive(Clone, Debug)]
pub struct WrittenEntry {
    pub name: String,
    pub span: SourceSpan,
}

pub struct DeclaredEntry<'a> {
    pub written: WrittenEntry,
    pub label: String,
    pub directory: RelativePath,
    pub source: DeclaredSource<'a>,
}

pub enum DeclaredSource<'a> {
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

pub fn declared_entries<'a>(
    flat: &'a FlatTarget,
    locked: &ResolvedTarget,
) -> Vec<DeclaredEntry<'a>> {
    let scope = &flat.scope;
    let addons = scope.addons().filter_map(|(addon, directory)| {
        let line = addon.value.source.line();
        let is_locked = locked.entries.iter().any(|held| {
            held.declared_as == DeclaredAs::Use
                && held.directory == *directory
                && held.label == line
        });

        is_locked.then(|| DeclaredEntry {
            written: WrittenEntry {
                name: addon.value.source.entry_name(),
                span: addon.span,
            },
            label: line,
            directory: directory.clone(),
            source: DeclaredSource::Use(&addon.value),
        })
    });
    let includes = scope.includes.iter().filter_map(|include| {
        let is_locked = locked.entries.iter().any(
            |held| matches!(&held.declared_as, DeclaredAs::Include(it) if *it == include.value),
        );

        is_locked.then(|| DeclaredEntry {
            written: WrittenEntry {
                name: include.value.entry_name(),
                span: include.span,
            },
            label: include.value.label(),
            directory: RelativePath::root(),
            source: DeclaredSource::Include,
        })
    });
    let packages = scope.packages().map(|(package, directory)| DeclaredEntry {
        written: WrittenEntry {
            name: package.value.name.clone(),
            span: package.span,
        },
        label: EntryNodeKind::Package.label(&package.value.name),
        directory: directory.clone(),
        source: DeclaredSource::Package,
    });

    addons.chain(includes).chain(packages).collect()
}
