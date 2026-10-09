use std::future::Future;

use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::TargetType,
    package::Package,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{miette, Report, Result};

use crate::{
    context::AppContext,
    export::{mrpack, packwiz},
    package_cache::{CachedPackages, ObjectFile},
};

pub fn needed_packages(target: &LockedTarget) -> Result<Vec<PackageEntry<'_>>> {
    let needs_files: fn(&Package) -> bool = match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => |_| true,
        TargetType::Packwiz => packwiz::needs_files,
        TargetType::Mrpack => mrpack::needs_files,
        TargetType::Unsup => return Err(cannot_build(target)),
    };

    Ok(target
        .package_entries()
        .filter(|entry| needs_files(entry.package))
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
        TargetType::Packwiz => {
            export_pack(target, parent, packwiz::export(ctx, target, cached)).await
        }
        TargetType::Mrpack => {
            let export = async { Ok(vec![mrpack::export(ctx, target, cached).await?]) };
            export_pack(target, parent, export).await
        }
        TargetType::Unsup => Err(cannot_build(target)),
    }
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
