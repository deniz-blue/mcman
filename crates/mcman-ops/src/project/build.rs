use std::{collections::HashSet, path::Path};

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget,
    lockfile::{LockedTarget, Lockfile},
};
use mcman_output::TaskReporter;
use miette::{miette, Result};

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
    target_file::TargetFile,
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
    let lockfile = update_lockfile(ctx, project, reuse, selection, reporter).await?;
    let targets = locked_targets(&lockfile, selected)?;
    let manifest = Location::Path(project.manifest_path.clone());
    let cached = cache_needed_packages(ctx, &manifest, &targets, reporter).await?;
    let exported = export_targets(ctx, project, &targets, &cached, reporter).await?;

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
    let entries: Vec<_> = targets
        .iter()
        .flat_map(|(_, locked)| needed_packages(locked))
        .collect();

    cache_packages(ctx, manifest, &entries, &reporter.task("Caching")).await
}

async fn export_targets(
    ctx: &AppContext,
    project: &Project,
    targets: &[SelectedTarget<'_, '_>],
    cached: &CachedPackages,
    reporter: &TaskReporter,
) -> Result<Vec<(InstalledTarget, HashSet<RelativePath>)>> {
    let task = reporter.task("Exporting");

    stream::iter(targets)
        .then(|(flat, locked)| {
            let task = &task;
            async move {
                let files = TargetFile::of_target(locked, cached)?;
                let root = path_clean::clean(flat.target.path.as_deref().unwrap_or(Path::new(".")));
                let folder = project.directory().join(&root);
                let installed = InstalledTarget {
                    name: locked.name.clone(),
                    files: target_files(ctx, locked, &files, &folder, task).await?,
                    root,
                };

                Ok::<_, miette::Report>((installed, overwritten_paths(locked, &files)))
            }
        })
        .try_collect()
        .await
}
