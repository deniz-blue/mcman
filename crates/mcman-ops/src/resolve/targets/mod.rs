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
        jobs::{Failure, Failures, Rows},
        platform::{resolve_platforms, DeclaredPlatforms},
        targets::{plan::Plan, settle::Settling},
        FetchedThisRun, LockfileReuse,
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

/// what every job of one resolution needs
pub(super) struct Runner<'a> {
    pub app: &'a AppContext,
    pub manifest: &'a Location,
    pub this_run: &'a FetchedThisRun,
    pub reuse: &'a LockfileReuse,
    pub rows: Rows<'a>,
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
    let runner = Runner {
        app: ctx,
        manifest,
        this_run: &this_run,
        reuse,
        rows: Rows {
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
        .map(|((target, _), held)| DeclaredPlatforms {
            requested: &target.scope.platforms,
            held: held.map_or(&[][..], |held| held.platforms.as_slice()),
        })
        .collect();
    let mut failures = Failures::default();
    let platforms = resolve_platforms(&runner, &declared, &mut failures).await;

    let root = RelativePath::root();
    let mut plan = Plan::new(reuse, &root);
    let planned: Vec<_> = targets
        .iter()
        .zip(platforms.targets)
        .enumerate()
        .map(|(index, ((target, _), platforms))| plan.target(index, target, held[index], platforms))
        .collect();
    let fetched = plan.fetch(&runner, &mut failures).await;

    let targets = planned
        .into_iter()
        .zip(targets)
        .enumerate()
        .map(|(index, (planned, (target, locked)))| {
            let settling = Settling {
                failures: &mut failures,
                plan: &plan,
                fetched: &fetched,
                target: index,
                failed: Vec::new(),
            };

            settling.target(target, *locked, planned)
        })
        .collect();

    Resolutions {
        targets,
        failures: failures.into_hit(),
        reused_entries: platforms.reused + plan.count_never_needed(),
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
