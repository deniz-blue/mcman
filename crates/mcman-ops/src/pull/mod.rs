use std::{collections::HashSet, path::PathBuf};

use mcman_edit::kdl::KdlPack;
use mcman_io::{
    fs::{canonicalize_if_exists, read_text},
    location::Location,
    relative_path::RelativePath,
};
use mcman_mmc::Instance;
use mcman_model::{
    addons::AddonSource,
    flat::FlatTarget,
    lockfile::lockfile_path,
    manifest::{Include, TargetType},
};
use mcman_output::TaskReporter;
use mcman_types::Side;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    install::{load_installed, write_installed, InstalledTarget, STATE_FILE_NAME},
    package_cache::cache_packages,
    project::{resolve_lockfile, LockUpdate, Project, TargetSelection},
};

mod apply;
mod cache;
mod change;
mod folder;
mod identify;
mod manifest;
mod next_build;
mod plan;
mod renamed;
mod select;

pub use apply::apply_changes;
pub(crate) use cache::open_jar;
pub use cache::ChangeCache;
pub use change::{Action, Change, Event, FolderFile, NewUse, ProjectCopy, WrittenEntry};
pub(crate) use folder::{addon_folder, files_of_the_pack};
pub(crate) use renamed::deleted_files_the_pack_renamed;

use manifest::ManifestLayout;
use next_build::NextBuild;
use plan::Planner;

pub struct BuiltFolder {
    pub folder: PathBuf,
    pub record: InstalledTarget,
    is_instance: bool,
}

pub struct FolderChanges {
    pub target: String,
    pub folder: PathBuf,
    pub changes: Vec<Change>,
    record: InstalledTarget,
    is_instance: bool,
    manifest: String,
    target_side: Side,
}

impl BuiltFolder {
    pub async fn of_target(project: &Project, target: &str) -> Result<Self> {
        flat_target(project, target)?;
        let installed = load_installed(&project.manifest_path).await?;
        let Some(record) = installed.get(target).cloned() else {
            bail!(
                "`{target}` has not been built, so there is nothing to compare its folder with. Run `mcman build {target}` first"
            );
        };

        Ok(Self {
            folder: project.directory().join(&record.root),
            record,
            is_instance: false,
        })
    }

    pub async fn of_instance(
        project: &Project,
        target: &str,
        instance: &Instance,
    ) -> Result<Option<Self>> {
        let Some(game) = canonicalize_if_exists(&instance.game_folder()).await? else {
            return Ok(None);
        };
        let installed = load_installed(&project.manifest_path).await?;
        let record = installed
            .instance_build(&game)
            .filter(|record| record.name == target)
            .cloned();

        Ok(record.map(|record| Self {
            folder: record.root.clone(),
            record,
            is_instance: true,
        }))
    }
}

async fn save_record(project: &Project, record: InstalledTarget, is_instance: bool) -> Result<()> {
    let mut installed = load_installed(&project.manifest_path).await?;
    match is_instance {
        true => installed.set_instance_build(record),
        false => installed.set(record),
    }
    write_installed(&project.manifest_path, &installed).await?;

    Ok(())
}

pub async fn find_changes(
    ctx: &AppContext,
    project: &Project,
    built: &BuiltFolder,
    cache: &ChangeCache,
    reporter: &TaskReporter,
) -> Result<FolderChanges> {
    let target = built.record.name.clone();
    let flat = flat_target(project, &target)?;
    let kind = flat.target.kind;
    if !matches!(
        kind,
        TargetType::Files | TargetType::Client | TargetType::Server
    ) {
        bail!("`{target}` is a {kind} target. Only files, client and server targets hold a folder to pull from");
    }
    if !built.folder.is_dir() {
        bail!("`{}` is not there", built.folder.display());
    }

    let manifest = read_text(&project.manifest_path).await?;
    let LockUpdate { lockfile, broken } = resolve_lockfile(ctx, project, reporter).await?;
    if broken.includes_target(&target) {
        broken.into_result()?;
    }
    let locked = lockfile
        .target(&target)
        .ok_or_else(|| miette!("`{target}` is missing from the lockfile"))?;
    let entries: Vec<_> = locked.package_entries().collect();
    let location = Location::Path(project.manifest_path.clone());
    let (cached, failed) = cache_packages(
        ctx,
        &location,
        &entries,
        &reporter.task("Preparing"),
        |_| None,
    )
    .await;
    if let Some(failure) = failed.into_iter().next() {
        return Err(failure.error);
    }

    let planner = Planner {
        ctx,
        project,
        flat,
        platforms: &locked.platforms,
        next_build: NextBuild::of(project, flat, locked, &cached)?,
        layout: ManifestLayout::of(
            &KdlPack::parse(
                project.manifest_path.clone(),
                target.clone(),
                manifest.clone(),
            )
            .into_diagnostic()?,
        ),
        record: &built.record,
        cache,
        folder: canonicalize_if_exists(&built.folder)
            .await?
            .unwrap_or_else(|| built.folder.clone()),
    };
    let excluded = excluded_paths(project, &planner.folder).await?;
    let installed_by_mcman = recorded_paths(project, built).await?;
    let found = folder::files_of_the_pack(&planner.folder, excluded).await?;
    let new: Vec<RelativePath> = found
        .into_iter()
        .filter(|file| !installed_by_mcman.contains(&planner.folder.join(file)))
        .collect();
    let _task = reporter.task("Comparing");
    let changes = planner.changes(new).await?;

    Ok(FolderChanges {
        target,
        folder: built.folder.clone(),
        changes,
        record: built.record.clone(),
        is_instance: built.is_instance,
        manifest,
        target_side: kind.side(),
    })
}

fn flat_target<'a>(project: &'a Project, target: &str) -> Result<&'a FlatTarget> {
    let selection = TargetSelection::from_names(vec![target.to_owned()]);

    selection
        .select(&project.flat)?
        .first()
        .copied()
        .ok_or_else(|| miette!("there is no target named `{target}`"))
}

async fn recorded_paths(project: &Project, built: &BuiltFolder) -> Result<HashSet<PathBuf>> {
    let installed = load_installed(&project.manifest_path).await?;
    let folders = installed
        .targets
        .iter()
        .map(|record| (project.directory().join(&record.root), record))
        .chain([(built.folder.clone(), &built.record)]);
    let mut paths = HashSet::new();

    for (folder, record) in folders {
        let folder = canonicalize_if_exists(&folder).await?.unwrap_or(folder);
        paths.extend(record.files.iter().map(|file| folder.join(&file.path)));
    }

    Ok(paths)
}

async fn excluded_paths(project: &Project, folder: &std::path::Path) -> Result<Vec<PathBuf>> {
    let directory = project.directory();
    let mut paths: Vec<PathBuf> = vec![
        project.manifest_path.clone(),
        lockfile_path(&project.manifest_path),
        project.manifest_path.with_file_name(STATE_FILE_NAME),
    ];

    for flat in &project.flat.targets {
        if let Some(path) = &flat.target.path {
            paths.push(directory.join(path_clean::clean(path)));
        }
        let addons = flat.scope.addons().map(|(addon, _)| &addon.value.source);
        let inputs = flat
            .scope
            .packages()
            .flat_map(|(package, _)| package.value.inputs.iter().map(|input| &input.value));
        for source in addons.chain(inputs) {
            match source {
                AddonSource::File(file) => paths.push(directory.join(&file.from)),
                AddonSource::Folder(copied) => paths.push(directory.join(&copied.from)),
                _ => {}
            }
        }
        for include in &flat.scope.includes {
            let Some(location) = include.value.pack().location() else {
                continue;
            };
            if let Location::Path(path) =
                Location::Path(project.manifest_path.clone()).join(&location.to_string())?
            {
                if let Include::Packwiz(_) = include.value {
                    paths.extend(path.parent().map(PathBuf::from));
                }
                paths.push(path);
            }
        }
    }

    let mut excluded = Vec::new();
    for path in paths {
        let path = path_clean::clean(path);
        excluded.extend(canonicalize_if_exists(&path).await?);
    }
    excluded.retain(|path| !folder.starts_with(path));

    Ok(excluded)
}
