use std::{collections::HashSet, future::Future, path::Path};

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::TargetType,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::Result;

use crate::{
    context::AppContext,
    export::{curseforge, mrpack, packweave, packwiz, unsup},
    install::InstalledTarget,
    package_cache::ObjectFile,
    target_file::TargetFile,
};

pub fn needed_packages(target: &LockedTarget) -> Vec<PackageEntry<'_>> {
    let needs_files: fn(&PackageEntry<'_>) -> bool = match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server | TargetType::Unsup => |_| true,
        TargetType::Packwiz { .. } => |entry| packwiz::needs_files(entry.package),
        TargetType::Mrpack => |entry| mrpack::needs_files(entry.package),
        TargetType::CurseForge => curseforge::needs_files,
        TargetType::Packweave => packweave::needs_files,
    };

    target
        .package_entries()
        .filter(|entry| needs_files(entry))
        .collect()
}

pub async fn target_files(
    ctx: &AppContext,
    target: &LockedTarget,
    files: &[TargetFile],
    folder: &Path,
    built_before: Option<&InstalledTarget>,
    parent: &TaskHandle,
) -> Result<Vec<ObjectFile>> {
    match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => {
            files.iter().map(TargetFile::cached_at_path).collect()
        }
        TargetType::Packwiz { .. } => {
            let export = packwiz::export(ctx, target, files, parent);

            export_pack(target, parent, export).await
        }
        TargetType::Mrpack => {
            let export = async { Ok(vec![mrpack::export(ctx, target, files).await?]) };
            let exported = export_pack(target, parent, export).await?;
            warn_about_player_edits(parent, target, files);

            Ok(exported)
        }
        TargetType::CurseForge => {
            let export = async {
                let export = curseforge::export(ctx, target, files).await?;
                warn_about(parent, target, &export.not_on_curseforge);

                Ok(vec![export.archive])
            };
            let exported = export_pack(target, parent, export).await?;
            warn_about_player_edits(parent, target, files);

            Ok(exported)
        }
        TargetType::Packweave => {
            let export = packweave::export(ctx, target, files);
            let exported = export_pack(target, parent, export).await?;
            warn_about_player_edits(parent, target, files);

            Ok(exported)
        }
        TargetType::Unsup => {
            let missing = match built_before {
                Some(built) => unsup::version_missing_from(folder, built).await?,
                None => None,
            };
            let (version, files) = unsup::export(ctx, target, files, folder).await?;
            let label = format!("{} version {}", target.name, version.code);
            report_exported(parent, label, &files);
            if let Some(code) = missing {
                warn_about_lost_versions(parent, target, folder, code);
            }

            Ok(files)
        }
    }
}

pub fn overwritten_paths(target: &LockedTarget, files: &[TargetFile]) -> HashSet<RelativePath> {
    if !matches!(
        target.kind,
        TargetType::Files | TargetType::Client | TargetType::Server
    ) {
        return HashSet::new();
    }

    files
        .iter()
        .filter(|file| file.overwrite == Some(true))
        .map(|file| file.path.clone())
        .collect()
}

async fn export_pack(
    target: &LockedTarget,
    parent: &TaskHandle,
    export: impl Future<Output = Result<Vec<ObjectFile>>>,
) -> Result<Vec<ObjectFile>> {
    let task = parent.task(target.name.clone());
    let files = export.await?;
    task.finish(Outcome::Exported, Some(total_size(&files)));

    Ok(files)
}

fn warn_about_lost_versions(parent: &TaskHandle, target: &LockedTarget, folder: &Path, code: u32) {
    parent.warn(format!(
        "{}: version {code} was built before and `{}` no longer has it, so this starts again at version 1 and people who have the pack stop getting updates. Put the old folder back and build again to carry on",
        target.name,
        folder.display()
    ));
}

fn warn_about_player_edits(parent: &TaskHandle, target: &LockedTarget, files: &[TargetFile]) {
    let pack = match target.kind {
        TargetType::Mrpack => "an mrpack",
        TargetType::CurseForge => "a CurseForge pack",
        TargetType::Packweave => "a packweave pack",
        _ => return,
    };
    let list: String = files
        .iter()
        .filter(|file| file.overwrite == Some(false))
        .map(|file| format!("\n  {}", file.path))
        .collect();

    if !list.is_empty() {
        parent.warn(format!(
            "{}: {pack} can't say `meta:overwrite=#false`, so an update may replace:{list}",
            target.name
        ));
    }
}

fn warn_about(parent: &TaskHandle, target: &LockedTarget, paths: &[RelativePath]) {
    if paths.is_empty() {
        return;
    }
    let list: String = paths.iter().map(|path| format!("\n  {path}")).collect();
    parent.warn(format!(
        "{}: not on CurseForge, so put in overrides:{list}\nCurseForge may refuse a pack with these in it",
        target.name
    ));
}

fn report_exported(parent: &TaskHandle, label: String, files: &[ObjectFile]) {
    parent
        .task(label)
        .finish(Outcome::Exported, Some(total_size(files)));
}

fn total_size(files: &[ObjectFile]) -> Amount {
    Amount::Bytes(files.iter().map(|file| file.object.size).sum())
}
