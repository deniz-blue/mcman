use std::{collections::HashSet, path::Path};

use futures::{stream, StreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget,
    lockfile::{LockedTarget, Lockfile},
    package::ResolvedPackageHash,
};
use mcman_output::{Amount, TaskHandle, TaskReporter};
use miette::{miette, Result};

use crate::{
    after_a_warning, bracketed_unless_all,
    broken::{quoted, BrokenEntries, BrokenEntry},
    context::AppContext,
    install::{load_installed, Blacklist, InstalledTarget, InstalledTargets},
    package_cache::{cache_packages, CachedPackages, ObjectFile},
    project::{
        installer::TargetInstaller,
        resolve_lockfile,
        target_files::{needed_packages, overwritten_paths, target_files},
        update_lockfile, LockUpdate, Project, TargetSelection,
    },
    resolve::LockfileReuse,
    target_file::TargetFile,
};

type SelectedTarget<'f, 'l> = (&'f FlatTarget, &'l LockedTarget);

struct ExportedTarget {
    installed: InstalledTarget,
    overwritten: HashSet<RelativePath>,
    label: String,
    written_path: String,
    task: TaskHandle,
}

pub async fn build(
    ctx: &AppContext,
    project: &Project,
    selection: &TargetSelection,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<()> {
    let selected = selection.select(&project.flat)?;
    let LockUpdate {
        lockfile,
        mut broken,
    } = update_lockfile(ctx, project, reuse, reporter).await?;

    for entry in broken.take_unasked(selection) {
        reporter.warn(entry.warning(project.flat.targets.len()));
    }

    let resolved = selected
        .iter()
        .copied()
        .filter(|flat| !broken.includes_target(&flat.target.name))
        .collect();
    let targets = locked_targets(&lockfile, resolved)?;
    let manifest = Location::Path(project.manifest_path.clone());
    let cached = cache_needed_packages(
        ctx,
        &manifest,
        &targets,
        project.flat.targets.len(),
        reporter,
        &mut broken,
    )
    .await;
    let targets: Vec<SelectedTarget<'_, '_>> = targets
        .into_iter()
        .filter(|(flat, _)| !broken.includes_target(&flat.target.name))
        .collect();
    let installed = load_installed(&project.manifest_path).await?;
    let building = reporter.task("Building");
    let exported = export_targets(
        ctx,
        project,
        &targets,
        &cached,
        &installed,
        &building,
        &mut broken,
    )
    .await;

    let mut installer = TargetInstaller {
        ctx,
        project,
        installed,
        blacklist: Blacklist::new(project.directory(), &project.manifest_path).await?,
        task: building,
    };

    if let TargetSelection::All = selection {
        installer.uninstall_undeclared_targets(&mut broken).await?;
    }

    for ExportedTarget {
        installed,
        overwritten,
        label,
        written_path,
        task,
    } in exported
    {
        match installer.place_files(&installed, &overwritten).await {
            Ok(()) => {
                let size = installed.files.iter().map(|file| file.object.size).sum();
                installer.record(installed).await?;
                task.finish_target(label, Amount::Bytes(size), written_path);
            }
            Err(error) => broken.push_target(&installed.name, "install", error),
        }
    }

    let not_built: Vec<&str> = selected
        .iter()
        .map(|flat| flat.target.name.as_str())
        .filter(|name| broken.includes_target(name))
        .collect();
    if !not_built.is_empty() {
        reporter.warn(format!("not built: {}", quoted(&not_built)));
    }

    broken.into_result()
}

pub(crate) async fn exported_files(
    ctx: &AppContext,
    project: &Project,
    target: &str,
    reporter: &TaskReporter,
) -> Result<Vec<ObjectFile>> {
    let selection = TargetSelection::Named(vec![target.to_owned()]);
    let selected = selection.select(&project.flat)?;
    let LockUpdate {
        lockfile,
        mut broken,
    } = resolve_lockfile(ctx, project, reporter).await?;
    broken.take_unasked(&selection);
    broken.into_result()?;

    let targets = locked_targets(&lockfile, selected)?;
    let manifest = Location::Path(project.manifest_path.clone());
    let mut uncached = BrokenEntries::default();
    let cached = cache_needed_packages(
        ctx,
        &manifest,
        &targets,
        project.flat.targets.len(),
        reporter,
        &mut uncached,
    )
    .await;
    uncached.into_result()?;

    let [(_, locked)] = targets[..] else {
        return Err(miette!("there is no target named `{target}`"));
    };
    let files = TargetFile::of_target(locked, &cached)?;
    let task = reporter.task("Exporting");
    let exported = target_files(ctx, locked, &files, project.directory(), None, &task, "").await?;

    Ok(exported.files)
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
    target_count: usize,
    reporter: &TaskReporter,
    broken: &mut BrokenEntries,
) -> CachedPackages {
    let entries: Vec<_> = targets
        .iter()
        .flat_map(|(_, locked)| needed_packages(locked))
        .collect();
    let users_of = |id: &ResolvedPackageHash| -> Vec<&str> {
        targets
            .iter()
            .filter(|(_, locked)| needed_packages(locked).iter().any(|entry| entry.id == *id))
            .map(|(flat, _)| flat.target.name.as_str())
            .collect()
    };
    let (cached, failed) =
        cache_packages(ctx, manifest, &entries, &reporter.task("Preparing"), |id| {
            bracketed_unless_all(&users_of(id), target_count)
        })
        .await;

    for failure in failed {
        let users = users_of(&failure.id)
            .into_iter()
            .map(str::to_owned)
            .collect();
        broken.push(BrokenEntry {
            name: failure.name,
            targets: users,
            error: failure.error,
        });
    }

    cached
}

async fn export_targets(
    ctx: &AppContext,
    project: &Project,
    targets: &[SelectedTarget<'_, '_>],
    cached: &CachedPackages,
    previously: &InstalledTargets,
    building: &TaskHandle,
    broken: &mut BrokenEntries,
) -> Vec<ExportedTarget> {
    let target_count = project.flat.targets.len();
    let exported: Vec<(&str, Result<_>)> = stream::iter(targets)
        .then(|(flat, locked)| async move {
            let export = async {
                let task = building.task(locked.name.clone());
                let files = TargetFile::of_target(locked, cached)?;
                let written = flat.target.path.as_deref().unwrap_or(Path::new("./"));
                let root = path_clean::clean(written);
                let folder = project.directory().join(&root);
                let previous = previously.get(&locked.name);
                let only_in = after_a_warning(&[&locked.name], target_count);
                let exported =
                    target_files(ctx, locked, &files, &folder, previous, &task, &only_in).await?;
                let label = match exported.unsup_version {
                    Some(version) => format!("{} version {version}", locked.name),
                    None => locked.name.clone(),
                };

                Ok(ExportedTarget {
                    installed: InstalledTarget {
                        name: locked.name.clone(),
                        files: exported.files,
                        root,
                        files_before_first_build: Vec::new(),
                        left_out_for_own_mods: Vec::new(),
                    },
                    overwritten: overwritten_paths(locked, &files),
                    label,
                    written_path: written.display().to_string(),
                    task,
                })
            };

            (locked.name.as_str(), export.await)
        })
        .collect()
        .await;

    exported
        .into_iter()
        .filter_map(|(name, export)| {
            export
                .map_err(|error| broken.push_target(name, "export", error))
                .ok()
        })
        .collect()
}
