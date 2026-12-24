use std::path::Path;

use mcman_io::{
    fs::{write_atomically, FsError},
    kdl_file::{read_kdl_file_or_default, KdlFileError},
    location::Location,
};
use mcman_kdl::KdlWrite;
use mcman_model::lockfile::{lockfile_path, LockedTarget, Lockfile};
use mcman_output::{TaskHandle, TaskReporter};
use miette::Result;

use crate::{
    broken::BrokenEntries,
    context::AppContext,
    project::Project,
    resolve::{resolve_all, resolve_target, FetchedThisRun, LockfileReuse},
};

pub struct LockUpdate {
    pub lockfile: Lockfile,
    pub broken: BrokenEntries,
}

pub async fn update_lockfile(
    ctx: &AppContext,
    project: &Project,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<LockUpdate> {
    let held = load_lockfile(&project.manifest_path).await?;
    let LockUpdate { lockfile, broken } = resolve_on(ctx, project, &held, reuse, reporter).await?;

    if lockfile != held {
        write_lockfile(&project.manifest_path, &lockfile).await?;
    }

    Ok(LockUpdate { lockfile, broken })
}

pub(crate) async fn resolve_lockfile(
    ctx: &AppContext,
    project: &Project,
    reporter: &TaskReporter,
) -> Result<LockUpdate> {
    let held = load_lockfile(&project.manifest_path).await?;

    resolve_on(ctx, project, &held, &LockfileReuse::Prefer, reporter).await
}

pub(crate) async fn locked_as_declared(
    ctx: &AppContext,
    project: &Project,
) -> Result<Option<Vec<LockedTarget>>> {
    let held = load_lockfile(&project.manifest_path).await?;
    let manifest = Location::Path(project.manifest_path.clone());
    let this_run = FetchedThisRun::default();
    let mut targets = Vec::with_capacity(project.flat.targets.len());

    for target in &project.flat.targets {
        let Some(locked) = held.target(&target.target.name) else {
            return Ok(None);
        };
        let resolved = resolve_target(
            ctx,
            &manifest,
            target,
            Some(locked),
            &LockfileReuse::Only,
            &this_run,
            &TaskHandle::silent(),
        )
        .await;
        if !resolved.errors.is_empty() {
            return Ok(None);
        }
        targets.extend(resolved.lock);
    }

    Ok(Some(targets))
}

async fn resolve_on(
    ctx: &AppContext,
    project: &Project,
    held: &Lockfile,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<LockUpdate> {
    let resolution = {
        let task = reporter.task("Resolving");
        resolve_all(
            ctx,
            &project.manifest_path,
            &project.flat,
            held,
            reuse,
            &task,
        )
        .await
        .map_err(|report| report.with_source_code(project.source.clone()))?
    };
    let broken = resolution.broken.with_source_code(&project.source);

    let lockfile = match resolution.targets == held.targets {
        true => held.clone(),
        false => held.clone().with_targets(resolution.targets),
    };

    Ok(LockUpdate { lockfile, broken })
}

async fn load_lockfile(manifest: &Path) -> Result<Lockfile, KdlFileError> {
    read_kdl_file_or_default(&lockfile_path(manifest)).await
}

async fn write_lockfile(manifest: &Path, lockfile: &Lockfile) -> Result<(), FsError> {
    write_atomically(&lockfile_path(manifest), lockfile.to_kdl_str().as_bytes()).await
}
