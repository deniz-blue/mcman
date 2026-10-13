use std::{collections::HashSet, path::Path};

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget,
    lockfile::{LockedTarget, Lockfile},
};
use mcman_output::TaskReporter;
use miette::{bail, miette, Result};

use crate::{
    context::AppContext,
    install::{load_installed, Blacklist, InstalledTarget},
    package_cache::{cache_packages, CachedPackages},
    project::{
        installer::TargetInstaller,
        target_files::{needed_packages, overwritten_paths, target_files},
        update_lockfile, Project, TargetSelection,
    },
    resolve::LockfileReuse,
};

type SelectedTarget<'f, 'l> = (&'f FlatTarget, &'l LockedTarget);

pub async fn build(
    ctx: &AppContext,
    project: &Project,
    selection: &TargetSelection,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<()> {
    let selected = selection.select(&project.flat)?;
    reject_file_operations(&selected)?;
    let lockfile = update_lockfile(ctx, project, reuse, reporter).await?;
    let targets = locked_targets(&lockfile, selected)?;
    let manifest = Location::Path(project.manifest_path.clone());
    let cached = cache_needed_packages(ctx, &manifest, &targets, reporter).await?;
    let exported = export_targets(ctx, &targets, &cached, reporter).await?;

    let mut installer = TargetInstaller {
        ctx,
        project,
        lockfile: &lockfile,
        installed: load_installed(&project.manifest_path).await?,
        blacklist: Blacklist::new(project.directory(), &project.manifest_path).await?,
        task: reporter.task("Installing"),
    };

    if let TargetSelection::All = selection {
        installer.uninstall_unlisted_targets().await?;
    }

    for (target, overwritten) in exported {
        installer.install(target, &overwritten).await?;
    }

    Ok(())
}

fn reject_file_operations(selected: &[&FlatTarget]) -> Result<()> {
    for directory in selected.iter().flat_map(|target| &target.scope.directories) {
        if let Some(copy) = directory.copies.first() {
            bail!(
                "`fs:copy` to `{}` cannot be built yet",
                directory.path.join(&copy.to)
            );
        }

        if let Some(symlink) = directory.symlinks.first() {
            bail!(
                "`fs:symlink` to `{}` cannot be built yet",
                directory.path.join(&symlink.to)
            );
        }
    }

    Ok(())
}

fn locked_targets<'f, 'l>(
    lockfile: &'l Lockfile,
    selected: Vec<&'f FlatTarget>,
) -> Result<Vec<SelectedTarget<'f, 'l>>> {
    selected
        .into_iter()
        .map(|flat| {
            let name = &flat.target.name;
            let locked = lockfile
                .target(name)
                .ok_or_else(|| miette!("`{name}` is missing from the lockfile"))?;

            Ok((flat, locked))
        })
        .collect()
}

async fn cache_needed_packages(
    ctx: &AppContext,
    manifest: &Location,
    targets: &[SelectedTarget<'_, '_>],
    reporter: &TaskReporter,
) -> Result<CachedPackages> {
    let needed = targets
        .iter()
        .map(|(_, locked)| needed_packages(locked))
        .collect::<Result<Vec<_>>>()?;
    let entries: Vec<_> = needed.into_iter().flatten().collect();

    cache_packages(ctx, manifest, &entries, &reporter.task("Caching")).await
}

async fn export_targets(
    ctx: &AppContext,
    targets: &[SelectedTarget<'_, '_>],
    cached: &CachedPackages,
    reporter: &TaskReporter,
) -> Result<Vec<(InstalledTarget, HashSet<RelativePath>)>> {
    let task = reporter.task("Exporting");

    stream::iter(targets)
        .then(|(flat, locked)| {
            let task = &task;
            async move {
                let installed = InstalledTarget {
                    name: locked.name.clone(),
                    root: path_clean::clean(flat.target.path.as_deref().unwrap_or(Path::new("."))),
                    files: target_files(ctx, locked, cached, task).await?,
                };

                Ok::<_, miette::Report>((installed, overwritten_paths(locked, cached)?))
            }
        })
        .try_collect()
        .await
}
