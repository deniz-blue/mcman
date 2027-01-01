use std::path::Path;

use mcman_io::{
    fs::{read_text_if_exists, write_atomically},
    location::Location,
};
use mcman_model::{
    lockfile::{lockfile_path, Lockfile},
    target::ResolvedTarget,
};
use mcman_output::{TaskHandle, TaskReporter};
use miette::{miette, Result};

use crate::{
    broken::BrokenEntries, context::AppContext, project::Project, resolve_all,
    reuse::LockfileReuse, targets::resolve_targets,
};

pub struct LockUpdate {
    pub targets: Vec<ResolvedTarget>,
    pub lockfile: Lockfile,
    pub broken: BrokenEntries,
}

impl LockUpdate {
    pub fn targets_unless_broken(self, target: &str) -> Result<Vec<ResolvedTarget>> {
        if self.broken.includes_target(target) {
            self.broken.into_all_errors()?;
        }

        Ok(self.targets)
    }
}

pub fn locked_target<'t>(targets: &'t [ResolvedTarget], name: &str) -> Result<&'t ResolvedTarget> {
    targets
        .iter()
        .find(|target| target.name == name)
        .ok_or_else(|| miette!("`{name}` is missing from the lockfile"))
}

pub async fn load_lockfile(manifest: &Path) -> Result<Option<Lockfile>> {
    let path = lockfile_path(manifest);
    let Some(text) = read_text_if_exists(&path).await? else {
        return Ok(None);
    };

    Ok(Lockfile::parse(&path.to_string_lossy(), &text)?)
}

pub async fn update_lockfile(
    ctx: &AppContext,
    project: &Project,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<LockUpdate> {
    let held = load_lockfile(&project.manifest_path).await?;
    let empty = Lockfile::default();
    let on = held.as_ref().unwrap_or(&empty);
    let update = resolve_on(ctx, project, on, reuse, reporter).await?;

    if reuse.resolves() && held.as_ref() != Some(&update.lockfile) {
        let path = lockfile_path(&project.manifest_path);
        write_atomically(&path, update.lockfile.to_json().as_bytes()).await?;
    }

    Ok(update)
}

pub async fn resolve_lockfile(
    ctx: &AppContext,
    project: &Project,
    reporter: &TaskReporter,
) -> Result<LockUpdate> {
    let held = load_lockfile(&project.manifest_path).await?;
    let held = held.unwrap_or_default();

    resolve_on(ctx, project, &held, &LockfileReuse::Prefer, reporter).await
}

pub async fn locked_as_declared(
    ctx: &AppContext,
    project: &Project,
) -> Result<Option<Vec<ResolvedTarget>>> {
    let held = load_lockfile(&project.manifest_path).await?;
    let manifest = Location::Path(project.manifest_path.clone());
    let targets: Vec<_> = project.flat.targets.iter().collect();
    let resolutions = resolve_targets(
        ctx,
        &manifest,
        &targets,
        &held.unwrap_or_default(),
        &LockfileReuse::Only,
        &TaskHandle::silent(),
    )
    .await;
    if !resolutions.failures.is_empty() {
        return Ok(None);
    }

    Ok(resolutions.targets.into_iter().collect())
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
        resolve_all(ctx, project, held, reuse, &task)
            .await
            .map_err(|report| report.with_source_code(project.source.clone()))?
    };
    let broken = resolution.broken.with_source_code(&project.source);

    Ok(LockUpdate {
        targets: resolution.targets,
        lockfile: resolution.lockfile,
        broken,
    })
}
