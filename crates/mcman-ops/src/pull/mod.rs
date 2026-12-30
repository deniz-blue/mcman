use std::path::{Path, PathBuf};

use mcman_edit::kdl::KdlPack;
use mcman_io::{
    fs::{canonicalize_if_exists, read_text},
    location::Location,
};
use mcman_mmc::Instance;
use mcman_model::manifest::TargetType;
use mcman_output::TaskReporter;
use mcman_types::Side;
use miette::{bail, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    install::{load_installed, write_installed, InstalledTarget},
    package_cache::TargetPackages,
    resolve::{
        broken::BrokenEntries,
        project::Project,
        selection::declared_target,
        update::{locked_target, resolve_lockfile},
    },
};

mod apply;
mod cache;
mod change;
mod compare;
mod copy_change;
mod folder;
mod identify;
mod jar_change;
mod manifest;
mod next_build;
mod plan;
mod removal;
mod renamed;
mod select;
mod target_in_project;
mod wording;

pub use apply::apply_changes;
pub(crate) use cache::open_jar;
pub use cache::ChangeCache;
pub use change::{Action, ByHandReason, Change, Event, NewUse, ProjectCopy};
pub(crate) use folder::{addon_folder, files_of_the_pack};
pub(crate) use renamed::deleted_files_the_pack_renamed;

use compare::compare;
use manifest::ManifestLayout;
use next_build::NextBuild;
use target_in_project::TargetInProject;

#[derive(Clone)]
pub struct BuiltFolder {
    pub folder: PathBuf,
    pub record: InstalledTarget,
    is_instance: bool,
}

pub struct FolderChanges {
    pub changes: Vec<Change>,
    built: BuiltFolder,
    manifest: String,
    target_side: Side,
}

impl BuiltFolder {
    pub async fn of_target(project: &Project, target: &str) -> Result<Self> {
        declared_target(&project.flat, target)?;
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

impl FolderChanges {
    pub fn target(&self) -> &str {
        &self.built.record.name
    }

    pub fn folder(&self) -> &Path {
        &self.built.folder
    }
}

async fn save_record(project: &Project, record: InstalledTarget, is_instance: bool) -> Result<()> {
    let mut installed = load_installed(&project.manifest_path).await?;
    if is_instance {
        installed.set_instance_build(record);
    } else {
        installed.set(record);
    }
    write_installed(&project.manifest_path, &installed).await?;

    Ok(())
}

fn check_holds_a_folder(target: &str, kind: TargetType, folder: &Path) -> Result<()> {
    if !matches!(
        kind,
        TargetType::Files | TargetType::Client | TargetType::Server
    ) {
        bail!("`{target}` is a {kind} target. Only files, client and server targets hold a folder to pull from");
    }
    if !folder.is_dir() {
        bail!("`{}` is not there", folder.display());
    }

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
    let flat = declared_target(&project.flat, &target)?;
    let kind = flat.target.kind;
    check_holds_a_folder(&target, kind, &built.folder)?;

    let manifest = read_text(&project.manifest_path).await?;
    let lockfile = resolve_lockfile(ctx, project, reporter)
        .await?
        .lockfile_unless_broken(&target)?;
    let locked = locked_target(&lockfile, &target)?;
    let listed = [(target.as_str(), locked.package_entries().collect())];
    let packages = TargetPackages {
        manifest: Location::Path(project.manifest_path.clone()),
        targets: &listed,
        target_count: 1,
    };
    let mut broken = BrokenEntries::default();
    let cached = packages.cache(ctx, |_| true, reporter, &mut broken).await;
    broken.into_first_result()?;

    let next_build = NextBuild::of(flat, locked, &cached)?;
    let pack = KdlPack::parse(
        project.manifest_path.clone(),
        target.clone(),
        manifest.clone(),
    )
    .into_diagnostic()?;
    let in_project = TargetInProject {
        project,
        flat,
        layout: ManifestLayout::of(&pack),
        pack,
    };
    let task = reporter.task("Comparing");
    let differences = compare(ctx, cache, project, built, next_build).await?;
    let changes = differences.into_changes(ctx, cache, &in_project).await?;
    drop(task);

    Ok(FolderChanges {
        changes,
        built: built.clone(),
        manifest,
        target_side: kind.side(),
    })
}
