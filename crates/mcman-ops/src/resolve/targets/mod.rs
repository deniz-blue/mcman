use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget,
    lockfile::{Locked, LockedTarget},
    satisfies::Satisfies,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        fetched_this_run::FetchedThisRun,
        jobs::{EntryTasks, Failure, Failures},
        platform::{resolve_platforms, DeclaredPlatforms},
        reuse::LockfileReuse,
        targets::{plan::ResolvePlan, settle::TargetLockBuilder},
    },
};

mod entry;
mod plan;
mod settle;

pub struct TargetResolution {
    pub lock: Option<LockedTarget>,
    pub failed: Vec<String>,
}

pub struct Resolutions {
    pub targets: Vec<TargetResolution>,
    pub failures: Vec<Failure>,
    pub reused_entries: usize,
}

pub(super) struct ResolveRun<'a> {
    pub app: &'a AppContext,
    pub manifest: &'a Location,
    pub this_run: &'a FetchedThisRun,
    pub reuse: &'a LockfileReuse,
    pub entry_tasks: EntryTasks<'a>,
}

pub async fn resolve_targets(
    ctx: &AppContext,
    manifest: &Location,
    targets: &[(&FlatTarget, Option<&LockedTarget>)],
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Resolutions {
    let names = targets
        .iter()
        .map(|(target, _)| target.target.name.as_str());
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
    let held: Vec<Option<&LockedTarget>> = targets
        .iter()
        .map(|(target, locked)| locked.filter(|locked| locked.kind == target.target.kind))
        .collect();
    let declared: Vec<DeclaredPlatforms> = targets
        .iter()
        .zip(&held)
        .map(|((target, _), held)| DeclaredPlatforms::new(target, *held))
        .collect();
    let mut failures = Failures::default();
    let platforms = resolve_platforms(&resolve_run, &declared, &mut failures).await;

    let root = RelativePath::root();
    let mut resolve_plan = ResolvePlan::new(reuse, &root);
    let planned: Vec<_> = targets
        .iter()
        .zip(platforms.targets)
        .enumerate()
        .map(|(index, ((target, _), platforms))| {
            resolve_plan.add_target(index, target, held[index], platforms)
        })
        .collect();
    let resolved_entries = resolve_plan
        .resolve_entries(&resolve_run, &mut failures)
        .await;

    let targets = planned
        .into_iter()
        .zip(targets)
        .enumerate()
        .map(|(index, (planned, (target, locked)))| {
            let lock_builder = TargetLockBuilder {
                failures: &mut failures,
                resolve_plan: &resolve_plan,
                resolved_entries: &resolved_entries,
                target: index,
                failed: Vec::new(),
            };

            lock_builder.build(target, *locked, planned)
        })
        .collect();

    Resolutions {
        targets,
        failures: failures.into_hit(),
        reused_entries: platforms.reused + resolve_plan.count_never_needed(),
    }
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
