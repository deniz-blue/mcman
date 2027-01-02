use futures::future::join_all;
use mcman_io::location::Location;
use mcman_model::{
    flat::FlatTarget, lockfile::Lockfile, platform::Platform, target::ResolvedTarget,
};
use mcman_output::TaskHandle;
use tokio::sync::Semaphore;

use crate::{
    affected_targets::bracketed_unless_all,
    context::{AppContext, CONCURRENCY},
    fetched_this_run::FetchedThisRun,
    locking::{LockKey, LockedLines},
    platform::resolve_platforms,
    resolved_once::ResolvedOnce,
    reuse::LockfileReuse,
    targets::{
        entry::{include_key, EntryAttempt},
        failures::{Failure, Failures},
        lock::lock_target,
    },
};

mod entry;
mod failures;
mod lock;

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
    pub held: LockedLines<'a>,
    pub phase: &'a TaskHandle,
    pub target_count: usize,
    pub limit: Semaphore,
}

struct TargetAttempts {
    addons: Vec<EntryAttempt>,
    includes: Vec<EntryAttempt>,
    packages: Vec<EntryAttempt>,
}

impl<'a> ResolveRun<'a> {
    pub fn task(&self, name: impl Into<String>, users: &[&str]) -> TaskHandle {
        let task = self.phase.task(name);
        if let Some(note) = bracketed_unless_all(users, self.target_count) {
            task.annotate(note);
        }

        task
    }

    async fn attempt_entries(
        &self,
        targets: &[(&'a FlatTarget, &[Platform])],
    ) -> (Vec<TargetAttempts>, usize) {
        let mut addons = ResolvedOnce::default();
        let mut includes = ResolvedOnce::default();
        let mut packages = ResolvedOnce::default();
        for (target, platforms) in targets {
            let user = target.target.name.as_str();
            for (addon, _) in target.scope.addons() {
                addons.declare(addon.source.lock_key(platforms), user);
            }
            for include in &target.scope.includes {
                includes.declare(include_key(include, platforms), user);
            }
            for (package, _) in target.scope.packages() {
                packages.declare(package.lock_key(platforms), user);
            }
        }

        let (addon_attempts, include_attempts, package_attempts) =
            tokio::join!(
                join_all(targets.iter().map(|(target, platforms)| {
                    join_all(
                        target.scope.addons().map(|(addon, _)| {
                            self.locked_or_resolved_addon(&addons, addon, platforms)
                        }),
                    )
                })),
                join_all(targets.iter().map(|(target, platforms)| {
                    join_all(target.scope.includes.iter().map(|include| {
                        self.locked_or_resolved_include(&includes, include, platforms)
                    }))
                })),
                join_all(targets.iter().map(|(target, platforms)| {
                    join_all(target.scope.packages().map(|(package, _)| {
                        self.locked_or_resolved_package(&packages, package, platforms)
                    }))
                })),
            );
        let attempts = addon_attempts
            .into_iter()
            .zip(include_attempts)
            .zip(package_attempts)
            .map(|((addons, includes), packages)| TargetAttempts {
                addons,
                includes,
                packages,
            });
        let reused = addons.count_never_resolved()
            + includes.count_never_resolved()
            + packages.count_never_resolved();

        (attempts.collect(), reused)
    }
}

pub async fn resolve_targets(
    ctx: &AppContext,
    manifest: &Location,
    targets: &[&FlatTarget],
    held: &Lockfile,
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Resolutions {
    let this_run = FetchedThisRun::default();
    let run = ResolveRun {
        app: ctx,
        manifest,
        this_run: &this_run,
        reuse,
        held: LockedLines::of(held),
        phase: parent,
        target_count: targets.len(),
        limit: Semaphore::new(CONCURRENCY),
    };
    let (platforms, reused_platforms) = resolve_platforms(&run, targets).await;
    let pinned: Vec<(&FlatTarget, &[Platform])> = targets
        .iter()
        .zip(&platforms)
        .filter_map(|(target, platforms)| Some((*target, platforms.as_deref().ok()?)))
        .collect();
    let (attempts, reused) = run.attempt_entries(&pinned).await;

    let mut attempts = attempts.into_iter();
    let mut lockfile = Lockfile::default();
    let mut failures = Failures::default();
    let targets = targets
        .iter()
        .zip(platforms)
        .enumerate()
        .map(|(index, (target, platforms))| match platforms {
            Ok(platforms) => {
                let attempts = attempts.next().expect("one per target with platforms");

                Some(lock_target(
                    index,
                    target,
                    platforms,
                    attempts,
                    &mut lockfile,
                    &mut failures,
                ))
            }
            Err(errors) => {
                for error in errors {
                    failures.hit("platform", error, index);
                }

                None
            }
        })
        .collect();

    Resolutions {
        targets,
        lockfile,
        failures: failures.into_vec(),
        reused_entries: reused_platforms + reused,
    }
}
