use std::{collections::HashSet, future::Future};

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::TargetType,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{miette, Report, Result};

use crate::{
    context::AppContext,
    export::{mrpack, packweave, packwiz},
    package_cache::{CachedPackages, ObjectFile},
};

pub fn needed_packages(target: &LockedTarget) -> Result<Vec<PackageEntry<'_>>> {
    let needs_files: fn(&PackageEntry<'_>) -> bool = match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => |_| true,
        TargetType::Packwiz { .. } => |entry| packwiz::needs_files(entry.package),
        TargetType::Mrpack => |entry| mrpack::needs_files(entry.package),
        TargetType::Packweave => packweave::needs_files,
        TargetType::Unsup => return Err(cannot_build(target)),
    };

    Ok(target
        .package_entries()
        .filter(|entry| needs_files(entry))
        .collect())
}

pub async fn target_files(
    ctx: &AppContext,
    target: &LockedTarget,
    cached: &CachedPackages,
    parent: &TaskHandle,
) -> Result<Vec<ObjectFile>> {
    match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => {
            package_files(target, cached)
        }
        TargetType::Packwiz { .. } => {
            export_pack(target, parent, packwiz::export(ctx, target, cached)).await
        }
        TargetType::Mrpack => {
            let export = async { Ok(vec![mrpack::export(ctx, target, cached).await?]) };
            export_pack(target, parent, export).await
        }
        TargetType::Packweave => {
            export_pack(target, parent, packweave::export(ctx, target, cached)).await
        }
        TargetType::Unsup => Err(cannot_build(target)),
    }
}

pub fn overwritten_paths(
    target: &LockedTarget,
    cached: &CachedPackages,
) -> Result<HashSet<RelativePath>> {
    if !matches!(
        target.kind,
        TargetType::Files | TargetType::Client | TargetType::Server
    ) {
        return Ok(HashSet::new());
    }

    let mut paths = HashSet::new();

    for entry in target.package_entries() {
        if entry.package.meta.overwrite == Some(true) {
            let files = cached.files_of(&entry)?;
            paths.extend(files.iter().map(|file| entry.directory.join(&file.path)));
        }
    }

    Ok(paths)
}

fn package_files(target: &LockedTarget, cached: &CachedPackages) -> Result<Vec<ObjectFile>> {
    let per_entry = target
        .package_entries()
        .map(|entry| {
            let files = cached.files_of(&entry)?;
            Ok(files
                .iter()
                .map(|file| file.in_directory(entry.directory))
                .collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(per_entry.into_iter().flatten().collect())
}

async fn export_pack(
    target: &LockedTarget,
    parent: &TaskHandle,
    export: impl Future<Output = Result<Vec<ObjectFile>>>,
) -> Result<Vec<ObjectFile>> {
    let task = parent.task(target.name.clone());
    let files = export.await?;
    let size = files.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Exported, Some(Amount::Bytes(size)));

    Ok(files)
}

fn cannot_build(target: &LockedTarget) -> Report {
    miette!("a `{}` target cannot be built yet", target.kind)
}
