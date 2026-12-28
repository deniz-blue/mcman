use std::{collections::HashSet, path::Path};

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::TargetType,
};
use mcman_output::TaskHandle;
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

pub struct ExportedFiles {
    pub files: Vec<ObjectFile>,
    pub unsup_version: Option<u32>,
}

impl ExportedFiles {
    fn of(files: Vec<ObjectFile>) -> Self {
        Self {
            files,
            unsup_version: None,
        }
    }
}

pub struct TargetFolder<'a> {
    pub path: &'a Path,
    pub built_before: Option<&'a InstalledTarget>,
    pub after_warnings: &'a str,
}

pub async fn target_files(
    ctx: &AppContext,
    target: &LockedTarget,
    files: &[TargetFile],
    folder: &TargetFolder<'_>,
    task: &TaskHandle,
) -> Result<ExportedFiles> {
    let TargetFolder {
        path: folder,
        built_before,
        after_warnings: only_in,
    } = *folder;
    match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => files
            .iter()
            .map(TargetFile::cached_at_path)
            .collect::<Result<_>>()
            .map(ExportedFiles::of),
        TargetType::Packwiz { .. } => packwiz::export(ctx, target, files, task, only_in)
            .await
            .map(ExportedFiles::of),
        TargetType::Mrpack => {
            let archive = mrpack::export(ctx, target, files).await?;
            warn_about_player_edits(task, target, files, only_in);

            Ok(ExportedFiles::of(vec![archive]))
        }
        TargetType::CurseForge => {
            let export = curseforge::export(ctx, target, files).await?;
            warn_about(task, &export.not_on_curseforge, only_in);
            warn_about_player_edits(task, target, files, only_in);

            Ok(ExportedFiles::of(vec![export.archive]))
        }
        TargetType::Packweave => {
            let exported = packweave::export(ctx, target, files).await?;
            warn_about_player_edits(task, target, files, only_in);

            Ok(ExportedFiles::of(exported))
        }
        TargetType::Unsup => {
            let missing = match built_before {
                Some(built) => unsup::version_missing_from(folder, built).await?,
                None => None,
            };
            let (version, files) = unsup::export(ctx, target, files, folder).await?;
            if let Some(code) = missing {
                warn_about_lost_versions(task, folder, code, only_in);
            }

            Ok(ExportedFiles {
                files,
                unsup_version: Some(version.code),
            })
        }
    }
}

pub fn overwritten_paths(target: &LockedTarget, files: &[TargetFile]) -> HashSet<RelativePath> {
    paths_marked(target, files, true)
}

pub fn paths_left_to_players(target: &LockedTarget, files: &[TargetFile]) -> HashSet<RelativePath> {
    paths_marked(target, files, false)
}

fn paths_marked(
    target: &LockedTarget,
    files: &[TargetFile],
    overwrite: bool,
) -> HashSet<RelativePath> {
    if !matches!(
        target.kind,
        TargetType::Files | TargetType::Client | TargetType::Server
    ) {
        return HashSet::new();
    }

    files
        .iter()
        .filter(|file| file.overwrite == Some(overwrite))
        .map(|file| file.path.clone())
        .collect()
}

fn warn_about_lost_versions(parent: &TaskHandle, folder: &Path, code: u32, only_in: &str) {
    parent.warn(format!(
        "version {code} was built before and `{}` no longer has it, so this starts again at version 1 and people who have the pack stop getting updates. Put the old folder back and build again to carry on{only_in}",
        folder.display()
    ));
}

fn warn_about_player_edits(
    parent: &TaskHandle,
    target: &LockedTarget,
    files: &[TargetFile],
    only_in: &str,
) {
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
            "{pack} can't say `meta:overwrite=#false`, so an update may replace{only_in}:{list}"
        ));
    }
}

fn warn_about(parent: &TaskHandle, paths: &[RelativePath], only_in: &str) {
    if paths.is_empty() {
        return;
    }
    let list: String = paths.iter().map(|path| format!("\n  {path}")).collect();
    parent.warn(format!(
        "not on CurseForge, so put in overrides{only_in}:{list}\nCurseForge may refuse a pack with these in it"
    ));
}
