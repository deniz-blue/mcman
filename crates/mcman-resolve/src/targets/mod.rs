use mcman_io::location::Location;
use mcman_model::{flat::FlatTarget, lockfile::Lockfile, target::ResolvedTarget};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    fetched_this_run::FetchedThisRun,
    jobs::{EntryTasks, Failure, Failures},
    locking::LockedLines,
    platform::{resolve_platforms, DeclaredPlatforms},
    reuse::LockfileReuse,
    targets::{plan::ResolvePlan, settle::TargetLockBuilder},
};

mod entry;
mod plan;
mod settle;

pub struct Resolutions {
    pub targets: Vec<Option<ResolvedTarget>>,
    pub lockfile: Lockfile,
    pub failures: Vec<Failure>,
    pub reused_entries: usize,
}

pub struct ResolveRun<'a> {
    pub app: &'a AppContext,
    pub manifest: &'a Location,
    pub this_run: &'a FetchedThisRun,
    pub reuse: &'a LockfileReuse,
    pub entry_tasks: EntryTasks<'a>,
}

pub async fn resolve_targets(
    ctx: &AppContext,
    manifest: &Location,
    targets: &[&FlatTarget],
    held: &Lockfile,
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Resolutions {
    let names = targets.iter().map(|target| target.target.name.as_str());
    let this_run = FetchedThisRun::default();
    let resolve_run = ResolveRun {
        app: ctx,
        manifest,
        this_run: &this_run,
        reuse,
        entry_tasks: EntryTasks {
            phase: parent,
            targets: names.collect(),
        },
    };
    let held = LockedLines::of(held);
    let declared: Vec<DeclaredPlatforms> = targets
        .iter()
        .map(|target| DeclaredPlatforms::new(target, held))
        .collect();
    let mut failures = Failures::default();
    let platforms = resolve_platforms(&resolve_run, &declared, &mut failures).await;

    let mut resolve_plan = ResolvePlan::new(reuse, held);
    let planned: Vec<_> = targets
        .iter()
        .zip(platforms.targets)
        .enumerate()
        .map(|(index, (target, platforms))| resolve_plan.add_target(index, target, platforms))
        .collect();
    let resolved_entries = resolve_plan
        .resolve_entries(&resolve_run, &mut failures)
        .await;

    let mut lockfile = Lockfile::default();
    let targets = planned
        .into_iter()
        .zip(targets)
        .enumerate()
        .map(|(index, (planned, target))| {
            let lock_builder = TargetLockBuilder {
                failures: &mut failures,
                resolved_entries: &resolved_entries,
                lockfile: &mut lockfile,
                target: index,
            };

            Some(lock_builder.build(target, planned?))
        })
        .collect();

    Resolutions {
        targets,
        lockfile,
        failures: failures.into_hit(),
        reused_entries: platforms.reused + resolve_plan.count_never_needed(),
    }
}
