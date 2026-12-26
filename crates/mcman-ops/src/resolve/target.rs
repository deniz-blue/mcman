use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonSource, PackageMeta},
    flat::FlatTarget,
    lockfile::{DeclaredPackage, Locked, LockedAddon, LockedInclude, LockedPackage, LockedTarget},
    manifest::{EntryKind, Include, IncludedFrom, IncludedPack, Package},
    package::ResolvedPackage,
    platform::Platform,
    satisfies::Satisfies,
};
use mcman_output::{Amount, TaskHandle};
use mcman_types::Side;
use tokio::sync::Semaphore;

use crate::{
    context::{AppContext, CONCURRENCY},
    diff::AddonState,
    resolve::{
        addon::resolve_addon,
        include::resolve_include,
        jobs::{Failure, Failures, Job, Jobs, Rows},
        package::{recipe_of, reread_local_inputs, resolve_package},
        platform::{resolve_platforms, DeclaredPlatforms},
        reuse::{resolve_again, EntryName, Found},
        FetchedThisRun, LockfileReuse, ProviderError, ResolveError, Resolved,
    },
};

pub struct TargetResolution {
    pub lock: Option<LockedTarget>,
    pub failed: Vec<String>,
}

pub struct Resolutions {
    pub targets: Vec<TargetResolution>,
    pub failures: Vec<Failure>,
    pub reused_entries: usize,
}

struct AddonKey<'a> {
    declared: &'a Spanned<Addon>,
    platforms: Vec<Platform>,
    folder: &'a RelativePath,
}

impl PartialEq for AddonKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.declared.value.source == other.declared.value.source
            && self.platforms == other.platforms
            && self.folder == other.folder
    }
}

struct IncludeKey<'a> {
    declared: &'a Spanned<Include>,
    side: Side,
    platforms: Vec<Platform>,
    locked_use: Option<AddonSource>,
}

impl PartialEq for IncludeKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.declared.value == other.declared.value
            && self.side == other.side
            && self.platforms == other.platforms
            && self.locked_use == other.locked_use
    }
}

struct PackageKey<'a> {
    declared: &'a Spanned<Package>,
    requested: DeclaredPackage,
    platforms: Vec<Platform>,
    folder: &'a RelativePath,
    reread: Option<LockedPackage>,
}

impl PartialEq for PackageKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.requested == other.requested
            && self.platforms == other.platforms
            && self.folder == other.folder
            && self.reread == other.reread
    }
}

enum Source<D> {
    Held(Locked<D>),
    Job(usize),
}

struct Wanted<'a, D> {
    held: Option<Locked<D>>,
    source: Source<D>,
    folder: &'a RelativePath,
    meta: PackageMeta,
}

struct Planned<'a> {
    platforms: Vec<Platform>,
    is_reusable: bool,
    failed: Vec<usize>,
    addons: Vec<Wanted<'a, AddonSource>>,
    includes: Vec<Wanted<'a, Include>>,
    packages: Vec<Wanted<'a, DeclaredPackage>>,
}

pub async fn resolve_targets(
    ctx: &AppContext,
    manifest: &Location,
    targets: &[(&FlatTarget, Option<&LockedTarget>)],
    reuse: &LockfileReuse,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Resolutions {
    let rows = Rows {
        phase: parent,
        targets: targets
            .iter()
            .map(|(target, _)| target.target.name.as_str())
            .collect(),
    };
    let mut failures = Failures::default();
    let mut reused_entries = 0;
    let root = RelativePath::root();
    let empty = LockedTarget::default();
    let held: Vec<Option<&LockedTarget>> = targets
        .iter()
        .map(|(target, locked)| locked.filter(|locked| locked.kind == target.target.kind))
        .collect();
    let declared: Vec<DeclaredPlatforms> = targets
        .iter()
        .zip(&held)
        .map(|((target, _), held)| DeclaredPlatforms {
            requested: &target.scope.platforms,
            held: held.map_or(&[][..], |held| held.platforms.as_slice()),
        })
        .collect();
    let platforms = resolve_platforms(
        ctx,
        &declared,
        reuse,
        &rows,
        &mut failures,
        &mut reused_entries,
    )
    .await;

    let mut addon_jobs = Jobs::new();
    let mut include_jobs = Jobs::new();
    let mut package_jobs = Jobs::new();
    let mut plans = Vec::with_capacity(targets.len());

    for (index, ((target, _), resolved)) in targets.iter().zip(platforms).enumerate() {
        let is_stopped = !resolved.failed.is_empty() && reuse.resolves();
        if is_stopped {
            plans.push((resolved.failed, None));
            continue;
        }
        let platforms = match resolved.failed.is_empty() {
            true => resolved.platforms,
            false => declared[index].held.to_vec(),
        };
        let reusable = held[index].filter(|held| !reuse.resolves() || held.platforms == platforms);
        let held = reusable.unwrap_or(&empty);
        let mut plan = Planned {
            platforms: platforms.clone(),
            is_reusable: reusable.is_some(),
            failed: resolved.failed.clone(),
            addons: Vec::new(),
            includes: Vec::new(),
            packages: Vec::new(),
        };

        for (addon, folder) in target.scope.addons() {
            let meta = PackageMeta::from(&addon.meta);
            let held = find_locked(&held.addons, &addon.source, folder)
                .map(|held| with_meta(held.clone(), &meta));
            let key = AddonKey {
                declared: addon,
                platforms: platforms.clone(),
                folder,
            };
            let reused = addon
                .source
                .is_pinned_by_lockfile()
                .then(|| reuse.held(&addon.value, held.as_ref()))
                .flatten();
            let source = match reused {
                Some(reused) => {
                    addon_jobs.locked_for(index, key);
                    Source::Held(reused)
                }
                None => Source::Job(addon_jobs.needed_by(index, key)),
            };
            plan.addons.push(Wanted {
                held,
                source,
                folder,
                meta,
            });
        }

        for include in &target.scope.includes {
            let locked_use = locked_use_of(&held.includes, &include.value)
                .filter(|_| reuse.reuses(&include.value.entry_name()));
            let held = find_locked(&held.includes, &include.value, &root).cloned();
            let platforms = match include.value.pack().from {
                IncludedFrom::Use(_) => platforms.clone(),
                IncludedFrom::Location(_) => Vec::new(),
            };
            let key = IncludeKey {
                declared: include,
                side: target.target.kind.side(),
                platforms,
                locked_use,
            };
            let source = match reuse.held(&include.value, held.as_ref()) {
                Some(reused) => {
                    include_jobs.locked_for(index, key);
                    Source::Held(reused)
                }
                None => Source::Job(include_jobs.needed_by(index, key)),
            };
            plan.includes.push(Wanted {
                held,
                source,
                folder: &root,
                meta: PackageMeta::default(),
            });
        }

        for (declaration, folder) in target.scope.packages() {
            let requested = DeclaredPackage {
                name: declaration.name.clone(),
                declaration_hash: declaration.content_hash(),
            };
            let held = find_locked(&held.packages, &requested, folder).cloned();
            let reread = held
                .clone()
                .filter(|_| declaration.reads_local_files() && reuse.reuses(&declaration.name));
            let is_reread = reread.is_some();
            let key = PackageKey {
                declared: declaration,
                requested,
                platforms: platforms.clone(),
                folder,
                reread,
            };
            let reused = (!is_reread)
                .then(|| reuse.held(&declaration.value, held.as_ref()))
                .flatten();
            let source = match reused {
                Some(reused) => {
                    package_jobs.locked_for(index, key);
                    Source::Held(reused)
                }
                None => Source::Job(package_jobs.needed_by(index, key)),
            };
            plan.packages.push(Wanted {
                held,
                source,
                folder,
                meta: PackageMeta::from(&declaration.meta),
            });
        }

        plans.push((Vec::new(), Some(plan)));
    }

    let resolve_addon_job = async |job: &Job<AddonKey<'_>>| {
        let AddonKey {
            declared,
            platforms,
            folder,
        } = &job.key;
        let name = declared.value.entry_name();
        let task = rows.row(name.clone(), &job.targets);
        let label = EntryKind::Use.label(&declared.source);
        let is_pinned = declared.source.is_pinned_by_lockfile();
        let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
            let resolved = resolve_addon(
                ctx,
                manifest,
                &declared.source,
                platforms,
                folder,
                this_run,
                task,
            )
            .await?;
            let version = resolved
                .version_number
                .clone()
                .or_else(|| AddonState::version_of(&resolved.resolved, folder, &resolved.packages));
            let row = match version {
                Some(version) => format!("{name} {version}"),
                None => name.clone(),
            };
            let size = total_size(&resolved);

            Ok(Found {
                resolved,
                row,
                size,
            })
        };

        match is_pinned {
            true => reuse.resolve_new(task, label, declared.span, resolve).await,
            false => resolve_again(task, label, declared.span, resolve).await,
        }
    };
    let resolve_include_job = async |job: &Job<IncludeKey<'_>>| {
        let IncludeKey {
            declared,
            side,
            platforms,
            locked_use,
        } = &job.key;
        let name = declared.value.entry_name();
        let task = rows.row(name.clone(), &job.targets);
        let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
            let include = match locked_use {
                Some(source) => using(&declared.value, source.clone()),
                None => declared.value.clone(),
            };
            let resolved =
                resolve_include(ctx, manifest, &include, platforms, *side, this_run, task).await?;
            let size = total_size(&resolved);

            Ok(Found {
                resolved,
                row: name.clone(),
                size,
            })
        };

        reuse
            .resolve_new(task, declared.value.label(), declared.span, resolve)
            .await
    };
    let resolve_package_job = async |job: &Job<PackageKey<'_>>| {
        let PackageKey {
            declared,
            requested,
            platforms,
            folder,
            reread,
        } = &job.key;
        let task = rows.row(declared.name.clone(), &job.targets);
        let label = EntryKind::Package.label(&declared.name);
        let found = |resolved| Found {
            resolved,
            row: declared.name.clone(),
            size: None,
        };

        match reread {
            Some(held) => {
                let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
                    let package = reread_package(
                        ctx, manifest, declared, held, platforms, reuse, this_run, task,
                    )
                    .await?;

                    Ok(found(package))
                };

                resolve_again(task, label, declared.span, resolve).await
            }
            None => {
                let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
                    let package =
                        resolve_package(ctx, manifest, declared, platforms, folder, this_run, task)
                            .await?;
                    let resolved = Resolved::new(requested.clone(), package);

                    Ok(found(lock(resolved, (*folder).clone())))
                };

                reuse.resolve_new(task, label, declared.span, resolve).await
            }
        }
    };
    let limit = Semaphore::new(CONCURRENCY);
    let (addons, includes, packages) = tokio::join!(
        addon_jobs.run(&limit, resolve_addon_job),
        include_jobs.run(&limit, resolve_include_job),
        package_jobs.run(&limit, resolve_package_job),
    );
    let addons =
        addon_jobs.record_failures(addons, &mut failures, |key| key.declared.value.entry_name());
    let includes = include_jobs.record_failures(includes, &mut failures, |key| {
        key.declared.value.entry_name()
    });
    let packages =
        package_jobs.record_failures(packages, &mut failures, |key| key.declared.name.clone());

    reused_entries += addon_jobs.count_never_needed()
        + include_jobs.count_never_needed()
        + package_jobs.count_never_needed();

    let targets = plans
        .into_iter()
        .zip(targets)
        .enumerate()
        .map(|(index, ((stopped_by, plan), (target, locked)))| {
            let Some(mut plan) = plan else {
                return TargetResolution {
                    lock: locked.cloned(),
                    failed: names_of(&failures, &stopped_by),
                };
            };

            let addons: Vec<LockedAddon> = plan
                .addons
                .into_iter()
                .filter_map(|wanted| match wanted.source {
                    Source::Held(held) => Some(held),
                    Source::Job(job) => match &addons[job] {
                        Some(Ok(resolved)) => {
                            let locked = lock(resolved.clone(), wanted.folder.clone());
                            let locked = with_meta(locked, &wanted.meta);
                            let declared = &addon_jobs.get(job).key.declared;
                            if !declared.source.is_pinned_by_lockfile()
                                && !is_kept(reuse, &wanted.held, &locked)
                            {
                                let label = EntryKind::Use.label(&declared.source);
                                let error = ResolveError::not_locked(&label, declared.span);
                                let name = declared.value.entry_name();
                                let failure = failures.add(name, error);
                                failures.hit(failure, index);
                                plan.failed.push(failure);
                                return wanted.held;
                            }
                            Some(locked)
                        }
                        Some(Err(failure)) => {
                            failures.hit(*failure, index);
                            plan.failed.push(*failure);
                            wanted.held
                        }
                        None => wanted.held,
                    },
                })
                .collect();
            let includes: Vec<LockedInclude> = plan
                .includes
                .into_iter()
                .filter_map(|wanted| match wanted.source {
                    Source::Held(held) => Some(held),
                    Source::Job(job) => match &includes[job] {
                        Some(Ok(resolved)) => Some(lock(resolved.clone(), wanted.folder.clone())),
                        Some(Err(failure)) => {
                            failures.hit(*failure, index);
                            plan.failed.push(*failure);
                            wanted.held
                        }
                        None => wanted.held,
                    },
                })
                .collect();
            let packages: Vec<LockedPackage> = plan
                .packages
                .into_iter()
                .filter_map(|wanted| {
                    let locked = match wanted.source {
                        Source::Held(held) => Some(held),
                        Source::Job(job) => match &packages[job] {
                            Some(Ok(resolved)) => {
                                let key = &package_jobs.get(job).key;
                                if key.reread.is_some() && !is_kept(reuse, &wanted.held, resolved) {
                                    let declared = key.declared;
                                    let label = EntryKind::Package.label(&declared.name);
                                    let error = ResolveError::not_locked(&label, declared.span);
                                    let failure = failures.add(declared.name.clone(), error);
                                    failures.hit(failure, index);
                                    plan.failed.push(failure);
                                    wanted.held
                                } else {
                                    Some(resolved.clone())
                                }
                            }
                            Some(Err(failure)) => {
                                failures.hit(*failure, index);
                                plan.failed.push(*failure);
                                wanted.held
                            }
                            None => wanted.held,
                        },
                    };

                    locked.map(|locked| with_meta(locked, &wanted.meta))
                })
                .collect();

            let failed = names_of(&failures, &plan.failed);
            let resolved = LockedTarget {
                name: target.target.name.clone(),
                kind: target.target.kind,
                platforms: plan.platforms,
                addons,
                includes,
                packages,
                meta: target.scope.meta.clone(),
            };
            let lock = match locked {
                Some(locked) if !plan.is_reusable && !failed.is_empty() => (*locked).clone(),
                _ => resolved,
            };

            TargetResolution {
                lock: Some(lock),
                failed,
            }
        })
        .collect();

    Resolutions {
        targets,
        failures: failures.into_hit(),
        reused_entries,
    }
}

fn is_kept<D: PartialEq>(reuse: &LockfileReuse, held: &Option<Locked<D>>, now: &Locked<D>) -> bool {
    reuse.resolves() || held.as_ref() == Some(now)
}

fn names_of(failures: &Failures, failed: &[usize]) -> Vec<String> {
    failed
        .iter()
        .map(|&failure| failures.name_of(failure).to_owned())
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn reread_package(
    ctx: &AppContext,
    manifest: &Location,
    declaration: &Spanned<Package>,
    held: &LockedPackage,
    platforms: &[Platform],
    reuse: &LockfileReuse,
    this_run: &FetchedThisRun,
    task: &TaskHandle,
) -> Result<LockedPackage, ResolveError> {
    let mut packages = Vec::with_capacity(held.packages.len());

    for package in &held.packages {
        let inputs = reread_local_inputs(
            ctx,
            manifest,
            declaration,
            package,
            platforms,
            this_run,
            task,
        )
        .await?;
        let recipe = match inputs != package.inputs && reuse.resolves() {
            true => recipe_of(ctx, declaration, &inputs).await?,
            false => package.recipe.clone(),
        };
        packages.push(ResolvedPackage {
            inputs,
            recipe,
            meta: package.meta.clone(),
        });
    }

    Ok(Locked {
        resolved: held.resolved.clone(),
        directory: held.directory.clone(),
        packages,
    })
}

fn total_size<D>(resolved: &Resolved<D>) -> Option<Amount> {
    let total: u64 = resolved
        .packages
        .iter()
        .flat_map(ResolvedPackage::downloads)
        .filter_map(|download| download.size)
        .sum();

    (total > 0).then_some(Amount::Bytes(total))
}

fn locked_use_of(locked: &[LockedInclude], requested: &Include) -> Option<AddonSource> {
    locked.iter().find_map(|entry| {
        let pinned = &entry.resolved;
        let is_the_same_use = pinned.kind() == requested.kind()
            && pinned.pack().from.satisfies(&requested.pack().from);

        match &pinned.pack().from {
            IncludedFrom::Use(source) if is_the_same_use => Some(source.as_ref().clone()),
            _ => None,
        }
    })
}

fn using(include: &Include, source: AddonSource) -> Include {
    include.kind().holding(IncludedPack {
        from: IncludedFrom::Use(Box::new(source)),
        ..include.pack().clone()
    })
}

pub(crate) fn find_locked<'a, D: Satisfies>(
    entries: &'a [Locked<D>],
    requested: &D,
    directory: &RelativePath,
) -> Option<&'a Locked<D>> {
    entries
        .iter()
        .find(|entry| entry.directory == *directory && entry.resolved.satisfies(requested))
}

fn with_meta<D>(locked: Locked<D>, meta: &PackageMeta) -> Locked<D> {
    Locked {
        packages: locked
            .packages
            .into_iter()
            .map(|package| ResolvedPackage {
                meta: meta.clone(),
                ..package
            })
            .collect(),
        ..locked
    }
}

fn lock<D>(resolved: Resolved<D>, directory: RelativePath) -> Locked<D> {
    Locked {
        resolved: resolved.resolved,
        directory,
        packages: resolved.packages,
    }
}
