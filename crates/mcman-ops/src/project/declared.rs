use mcman_io::relative_path::RelativePath;
use mcman_model::{addons::Addon, flat::FlatTarget, lockfile::LockedTarget, manifest::EntryKind};
use miette::SourceSpan;

use crate::resolve::{find_locked, EntryName};

pub(crate) struct DeclaredEntry<'a> {
    pub label: String,
    pub directory: RelativePath,
    pub name: String,
    pub span: SourceSpan,
    pub source: DeclaredSource<'a>,
}

pub(crate) enum DeclaredSource<'a> {
    Use(&'a Addon),
    Include,
    Package,
}

pub(crate) fn declared_entries<'a>(
    flat: &'a FlatTarget,
    locked: &LockedTarget,
) -> Vec<DeclaredEntry<'a>> {
    let scope = &flat.scope;
    let addons = scope.addons().filter_map(|(addon, directory)| {
        let held = find_locked(&locked.addons, &addon.value.source, directory)?;

        Some(DeclaredEntry {
            label: EntryKind::Use.label(&held.resolved),
            directory: directory.clone(),
            name: addon.value.source.entry_name(),
            span: addon.span,
            source: DeclaredSource::Use(&addon.value),
        })
    });
    let root = RelativePath::root();
    let includes = scope.includes.iter().filter_map(|include| {
        let held = find_locked(&locked.includes, &include.value, &root)?;

        Some(DeclaredEntry {
            label: held.resolved.label(),
            directory: root.clone(),
            name: include.value.entry_name(),
            span: include.span,
            source: DeclaredSource::Include,
        })
    });
    let packages = scope.packages().map(|(package, directory)| DeclaredEntry {
        label: EntryKind::Package.label(&package.value.name),
        directory: directory.clone(),
        name: package.value.name.clone(),
        span: package.span,
        source: DeclaredSource::Package,
    });

    addons.chain(includes).chain(packages).collect()
}
