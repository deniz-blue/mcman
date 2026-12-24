use std::{
    collections::{HashMap, HashSet},
    io::BufReader,
    sync::Arc,
};

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget,
    lockfile::{LockedTarget, PackageEntry},
    package::ResolvedPackageHash,
    platform::Platform,
};
use mcman_output::TaskReporter;
use mcman_store::ObjectKey;
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};

use crate::{
    bracketed_unless_all,
    broken::{BrokenEntries, BrokenEntry},
    context::{AppContext, CONCURRENCY},
    package_cache::{cache_packages, packages_in_store, CachedPackages},
    project::{
        declared_entries, locked_as_declared, update_lockfile, DeclaredSource, LockUpdate, Project,
        TargetSelection,
    },
    resolve::LockfileReuse,
    target_file::TargetFile,
};

mod evaluate;
mod finding;
pub(crate) mod jar;
mod loader;
mod metadata;
mod summary;
mod version;

pub use finding::{Finding, Fix, ManifestEntry, Problem, Severity};
pub use summary::{CheckSummary, TargetsWithTheSameFindings};

use evaluate::{evaluate, Declaration, Runtime, TargetJar};
use jar::Jar;
use loader::JarLoader;

pub struct CheckReport {
    pub targets: Vec<CheckedTarget>,
    pub broken: BrokenEntries,
}

pub struct CheckedTarget {
    pub name: String,
    pub findings: Vec<Finding>,
}

struct TargetWithJars<'a> {
    flat: &'a FlatTarget,
    locked: &'a LockedTarget,
    jars: Vec<TargetJar>,
}

struct ListedJar {
    file: String,
    folder: String,
    side: Side,
    declaration: (RelativePath, String),
    key: ObjectKey,
}

pub async fn check_targets(
    ctx: &AppContext,
    project: &Project,
    selection: &TargetSelection,
    reporter: &TaskReporter,
) -> Result<CheckReport> {
    let selected = selection.select(&project.flat)?;
    let LockUpdate {
        lockfile,
        mut broken,
    } = update_lockfile(ctx, project, &LockfileReuse::Prefer, reporter).await?;

    for entry in broken.take_unasked(selection) {
        reporter.warn(entry.warning(project.flat.targets.len()));
    }

    let locked: Vec<(&FlatTarget, &LockedTarget)> = selected
        .into_iter()
        .filter(|flat| !broken.includes_target(&flat.target.name))
        .filter_map(|flat| Some((flat, lockfile.target(&flat.target.name)?)))
        .collect();
    let cached = cache_jars(ctx, project, &locked, reporter, &mut broken).await;
    let mut listed = Vec::new();

    for (flat, locked) in locked {
        if broken.includes_target(&flat.target.name) {
            continue;
        }
        match jar_files(locked, &cached) {
            Ok(files) => listed.push((flat, locked, files)),
            Err(error) => broken.push_target(&flat.target.name, "check", error),
        }
    }

    Ok(CheckReport {
        targets: checked_targets(ctx, listed, reporter).await?,
        broken,
    })
}

pub async fn check_without_downloading(
    ctx: &AppContext,
    project: &Project,
) -> Result<Option<Vec<CheckedTarget>>> {
    let Some(locked) = locked_as_declared(ctx, project).await? else {
        return Ok(None);
    };
    let entries: Vec<PackageEntry<'_>> = locked
        .iter()
        .flat_map(|locked| locked.package_entries().filter(may_hold_jars))
        .collect();
    let Some(cached) = packages_in_store(ctx, &entries).await? else {
        return Ok(None);
    };
    let listed = project
        .flat
        .targets
        .iter()
        .zip(&locked)
        .map(|(flat, locked)| Ok((flat, locked, jar_files(locked, &cached)?)))
        .collect::<Result<Vec<_>>>()?;

    checked_targets(ctx, listed, &TaskReporter::silent())
        .await
        .map(Some)
}

async fn checked_targets(
    ctx: &AppContext,
    listed: Vec<(&FlatTarget, &LockedTarget, Vec<ListedJar>)>,
    reporter: &TaskReporter,
) -> Result<Vec<CheckedTarget>> {
    let keys = listed.iter().flat_map(|(_, _, files)| files);
    let jars = read_jars(ctx, keys.map(|file| file.key.clone()).collect(), reporter).await?;
    let targets: Vec<TargetWithJars> = listed
        .into_iter()
        .map(|(flat, locked, files)| {
            let declarations = declarations(flat, locked);
            let jars = files
                .into_iter()
                .filter_map(|file| {
                    Some(TargetJar {
                        jar: jars.get(&file.key)?.clone(),
                        declared_in: declarations.get(&file.declaration).cloned(),
                        file: file.file,
                        folder: file.folder,
                        side: file.side,
                    })
                })
                .collect();

            TargetWithJars { flat, locked, jars }
        })
        .collect();

    Ok(targets
        .iter()
        .map(|target| CheckedTarget {
            name: target.locked.name.clone(),
            findings: findings_of(target, &targets),
        })
        .collect())
}

fn folder_of_jar(path: &RelativePath) -> Option<String> {
    let folder = path.parent()?.to_string();
    let is_jar = path.file_name()?.ends_with(".jar");

    (is_jar && matches!(folder.as_str(), "mods" | "plugins")).then_some(folder)
}

fn may_hold_jars(entry: &PackageEntry<'_>) -> bool {
    match entry.package.plain_downloads() {
        Some(downloads) => downloads
            .iter()
            .any(|download| folder_of_jar(&entry.directory.join(&download.path)).is_some()),
        None => true,
    }
}

async fn cache_jars(
    ctx: &AppContext,
    project: &Project,
    targets: &[(&FlatTarget, &LockedTarget)],
    reporter: &TaskReporter,
    broken: &mut BrokenEntries,
) -> CachedPackages {
    let entries: Vec<PackageEntry<'_>> = targets
        .iter()
        .flat_map(|(_, locked)| locked.package_entries().filter(may_hold_jars))
        .collect();
    let manifest = Location::Path(project.manifest_path.clone());
    let users_of = |id: &ResolvedPackageHash| -> Vec<&str> {
        targets
            .iter()
            .filter(|(_, locked)| locked.package_entries().any(|entry| entry.id == *id))
            .map(|(flat, _)| flat.target.name.as_str())
            .collect()
    };
    let (cached, failed) = cache_packages(
        ctx,
        &manifest,
        &entries,
        &reporter.task("Preparing"),
        |id| bracketed_unless_all(&users_of(id), project.flat.targets.len()),
    )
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

fn jar_files(locked: &LockedTarget, cached: &CachedPackages) -> Result<Vec<ListedJar>> {
    let files = TargetFile::of_target(locked, cached)?;

    Ok(files
        .into_iter()
        .filter_map(|file| {
            Some(ListedJar {
                folder: folder_of_jar(&file.path)?,
                file: file.path.file_name()?.to_owned(),
                side: file.side,
                key: file.contents.cached()?.object.key.clone(),
                declaration: (file.declaring_directory, file.declared_by),
            })
        })
        .collect())
}

async fn read_jars(
    ctx: &AppContext,
    keys: HashSet<ObjectKey>,
    reporter: &TaskReporter,
) -> Result<HashMap<ObjectKey, Arc<Jar>>> {
    let _task = reporter.task("Checking");

    stream::iter(keys)
        .map(|key| {
            let store = ctx.store.clone();

            async move {
                let jar = tokio::task::spawn_blocking(move || {
                    let file = store.objects().open(&key).into_diagnostic()?;
                    let jar = Jar::read(BufReader::new(file));

                    Ok::<_, miette::Report>((key, Arc::new(jar)))
                });

                jar.await.into_diagnostic()?
            }
        })
        .buffer_unordered(CONCURRENCY)
        .try_collect()
        .await
}

fn declarations(
    flat: &FlatTarget,
    locked: &LockedTarget,
) -> HashMap<(RelativePath, String), Declaration> {
    declared_entries(flat, locked)
        .into_iter()
        .map(|declared| {
            let is_updatable = match declared.source {
                DeclaredSource::Use(addon) => addon.source.is_pinned_by_lockfile(),
                DeclaredSource::Include | DeclaredSource::Package => true,
            };
            let declaration = Declaration {
                entry: ManifestEntry {
                    name: declared.name,
                    span: declared.span,
                },
                is_updatable,
                takes_side: !matches!(declared.source, DeclaredSource::Include),
            };

            ((declared.directory, declared.label), declaration)
        })
        .collect()
}

fn runtimes(target: &TargetWithJars<'_>) -> Vec<Runtime> {
    let platforms = &target.locked.platforms;
    let game = platforms.iter().find_map(|platform| match platform {
        Platform::Minecraft(_) => platform.pinned_version(),
        _ => None,
    });
    let target_side = target.locked.kind.side();
    let mut runtimes = Vec::new();

    for platform in platforms {
        let Some(loader) = JarLoader::of_platform(platform) else {
            continue;
        };
        let sides: &[Side] = match (loader.runs_mods(), target_side) {
            (false, Side::Client) => &[],
            (false, _) => &[Side::Server],
            (true, Side::Both) => &[Side::Client, Side::Server],
            (true, Side::Client) => &[Side::Client],
            (true, Side::Server) => &[Side::Server],
        };
        let loader_version = platform.pinned_version().map(|version| {
            let prefix = game.as_ref().map(|game| format!("{game}-"));
            let bare = prefix.and_then(|prefix| version.strip_prefix(&prefix).map(str::to_owned));
            bare.unwrap_or(version)
        });
        let is_loader_pinned = target.flat.scope.platforms.iter().any(|declared| {
            JarLoader::of_platform(&declared.value) == Some(loader)
                && declared.value.pinned_version().is_some()
        });

        runtimes.extend(sides.iter().map(|side| Runtime {
            loader,
            side: *side,
            game: game.clone(),
            loader_version: loader_version.clone(),
            is_loader_pinned,
            warns_about_sides: target_side != Side::Both,
        }));
    }

    runtimes
}

fn findings_of(target: &TargetWithJars<'_>, all: &[TargetWithJars<'_>]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();

    for runtime in runtimes(target) {
        for mut finding in evaluate(&runtime, &target.jars) {
            if let (Problem::MissingDependency { id, .. }, None) = (&finding.problem, &finding.fix)
            {
                finding.fix = provided_elsewhere(id, &runtime, target, all);
            }
            if !findings.iter_mut().any(|held| held.absorb(&finding)) {
                findings.push(finding);
            }
        }
    }
    findings.sort_by_key(|finding| finding.severity);

    findings
}

fn provided_elsewhere(
    id: &str,
    runtime: &Runtime,
    target: &TargetWithJars<'_>,
    all: &[TargetWithJars<'_>],
) -> Option<Fix> {
    let read = runtime.loader.metadata_files(runtime.game.as_deref());
    let provides = |installed: &TargetJar| {
        installed.folder == runtime.loader.folder()
            && installed.jar.declared.iter().any(|(file, mods)| {
                read.contains(file)
                    && mods
                        .iter()
                        .any(|metadata| metadata.id.eq_ignore_ascii_case(id))
            })
    };

    let left_out = all
        .iter()
        .flat_map(|other| &other.jars)
        .find(|installed| provides(installed) && !installed.side.overlaps(runtime.side));
    if let Some(installed) = left_out {
        let entry = installed.declared_in.as_ref()?.entry.name.clone();
        let side = installed.side;

        return Some(Fix::LeftOutBySide { entry, side });
    }

    let mut entry = None;
    let targets: Vec<String> = all
        .iter()
        .filter(|other| other.locked.name != target.locked.name)
        .filter_map(|other| {
            let installed = other.jars.iter().find(|installed| provides(installed))?;
            entry = entry
                .take()
                .or_else(|| Some(installed.declared_in.as_ref()?.entry.name.clone()));

            Some(other.locked.name.clone())
        })
        .collect();

    entry.map(|entry| Fix::OnlyInOtherTargets { entry, targets })
}
