use miette::Result;

use crate::{
    context::AppContext,
    lockfile::{load_lockfile, write_lockfile, Lockfile},
    output::TaskReporter,
    resolve::{resolve_all, LockfileReuse},
};

mod build;
mod installer;
mod project;
mod selection;
mod target_files;

pub use build::build;
pub use project::Project;
pub use selection::TargetSelection;

pub async fn update_lockfile(
    ctx: &AppContext,
    project: &Project,
    reuse: &LockfileReuse,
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
            &task,
        )
        .await
        .map_err(|report| report.with_source_code(project.source.clone()))?
    };
    let lockfile = held.with_targets(targets);

    write_lockfile(&project.manifest_path, &lockfile).await?;

    Ok(lockfile)
}
