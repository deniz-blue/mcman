use std::{collections::HashSet, path::Path};

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::{PackFormat, TargetType},
};
use mcman_output::TaskHandle;
use miette::Result;

use crate::{
    export::{
        curseforge, mrpack, packweave,
        packwiz::{self, PackwizFiles},
        unsup,
    },
    install::installed::InstalledTarget,
    project::targets::SelectedTarget,
};
use mcman_check::target_file::TargetFile;
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

pub fn needed_packages(kind: TargetType, target: &LockedTarget) -> Vec<PackageEntry<'_>> {
    let needs_files: fn(&PackageEntry<'_>) -> bool = match kind {
        TargetType::Files | TargetType::Client | TargetType::Server | TargetType::Unsup => |_| true,
        TargetType::Packwiz { .. } => packwiz::needs_files,
        TargetType::Mrpack => mrpack::needs_files,
        TargetType::CurseForge => curseforge::needs_files,
        TargetType::Packweave => packweave::needs_files,
    };

    target
        .package_entries(kind.side())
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

pub async fn export(
    ctx: &AppContext,
    target: SelectedTarget<'_, '_>,
    files: &[TargetFile],
    folder: &TargetFolder<'_>,
    task: &TaskHandle,
) -> Result<ExportedFiles> {
    let TargetFolder {
        path: folder,
        built_before,
        after_warnings: only_in,
    } = *folder;
    match target.declared.target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => files
            .iter()
            .map(TargetFile::cached_at_path)
            .collect::<Result<_>>()
            .map(ExportedFiles::of),
        TargetType::Packwiz { .. } => {
            let export = packwiz::export(ctx, target, files).await?;
            warn_about_unsup_toml(task, &export, only_in);

            Ok(ExportedFiles::of(export.files))
        }
        TargetType::Mrpack => {
            let archive = mrpack::export(ctx, target, files).await?;
            warn_about_player_edits(task, PackFormat::Mrpack, files, only_in);

            Ok(ExportedFiles::of(vec![archive]))
        }
        TargetType::CurseForge => {
            let export = curseforge::export(ctx, target, files).await?;
            warn_about(task, &export.not_on_curseforge, only_in);
            warn_about_player_edits(task, PackFormat::CurseForge, files, only_in);

            Ok(ExportedFiles::of(vec![export.archive]))
        }
        TargetType::Packweave => {
            let exported = packweave::export(ctx, target, files).await?;
            warn_about_player_edits(task, PackFormat::Packweave, files, only_in);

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

pub fn overwritten_paths(kind: TargetType, files: &[TargetFile]) -> HashSet<RelativePath> {
    paths_marked(kind, files, true)
}

pub fn paths_left_to_players(kind: TargetType, files: &[TargetFile]) -> HashSet<RelativePath> {
    paths_marked(kind, files, false)
}

fn paths_marked(kind: TargetType, files: &[TargetFile], overwrite: bool) -> HashSet<RelativePath> {
    if !matches!(
        kind,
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

fn warn_about_unsup_toml(parent: &TaskHandle, export: &PackwizFiles, only_in: &str) {
    if export.lacks_unsup_version {
        parent.warn(format!(
            "unsup only reads `unsup.toml` when the pack says which unsup it is for, so add `meta unsup=\"…\"` with the version your players run{only_in}"
        ));
    }
    if !export.flavors_without_metafile.is_empty() {
        parent.warn(format!(
            "`unsup.toml` gives flavors to metafiles the pack does not have, so they do nothing{only_in}: {}",
            export.flavors_without_metafile.join(", ")
        ));
    }
}

fn warn_about_lost_versions(parent: &TaskHandle, folder: &Path, code: u32, only_in: &str) {
    parent.warn(format!(
        "version {code} was built before and `{}` no longer has it, so this starts again at version 1 and people who have the pack stop getting updates. Put the old folder back and build again to carry on{only_in}",
        folder.display()
    ));
}

fn warn_about_player_edits(
    parent: &TaskHandle,
    format: PackFormat,
    files: &[TargetFile],
    only_in: &str,
) {
    let list: String = files
        .iter()
        .filter(|file| file.overwrite == Some(false))
        .map(|file| format!("\n  {}", file.path))
        .collect();

    if !list.is_empty() {
        parent.warn(format!(
            "{} can't say `meta:overwrite=#false`, so an update may replace{only_in}:{list}",
            format.pack_with_article()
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
