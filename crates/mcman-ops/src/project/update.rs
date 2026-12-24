use std::path::Path;

use mcman_io::{
    fs::{write_atomically, FsError},
    kdl_file::{read_kdl_file_or_default, KdlFileError},
};
use mcman_kdl::KdlWrite;
use mcman_model::lockfile::{lockfile_path, Lockfile};
use mcman_output::TaskReporter;
use miette::Result;

use crate::{
    context::AppContext,
    project::{Project, TargetSelection},
    resolve::{resolve_all, LockfileReuse},
};

pub async fn update_lockfile(
    ctx: &AppContext,
    project: &Project,
    reuse: &LockfileReuse,
    asked_for: &TargetSelection,
    reporter: &TaskReporter,
) -> Result<Lockfile> {
    let held = load_lockfile(&project.manifest_path).await?;
    let targets = {
        let task = reporter.task("Resolving");
        resolve_all(
            ctx,
            &project.manifest_path,
            &project.flat,
            &held,
            reuse,
            asked_for,
            &task,
        )
        .await
        .map_err(|report| report.with_source_code(project.source.clone()))?
    };

    if targets == held.targets {
        return Ok(held);
    }

    let lockfile = held.with_targets(targets);

    write_lockfile(&project.manifest_path, &lockfile).await?;

    Ok(lockfile)
}

async fn load_lockfile(manifest: &Path) -> Result<Lockfile, KdlFileError> {
    read_kdl_file_or_default(&lockfile_path(manifest)).await
}

async fn write_lockfile(manifest: &Path, lockfile: &Lockfile) -> Result<(), FsError> {
    write_atomically(&lockfile_path(manifest), lockfile.to_kdl_str().as_bytes()).await
}
