use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::Addon,
    flat::FlatTarget,
    lockfile::Entry,
    manifest::{Include, Package},
    platform::Platform,
};
use tokio::sync::Semaphore;

use crate::{
    context::CONCURRENCY,
    jobs::{EntryResults, Failures, LockedOrPending, SharedEntries},
    locking::{LockKey, LockedLines},
    platform::LockedPlatforms,
    reuse::LockfileReuse,
    targets::{
        entry::{AddonKey, IncludeKey, PackageKey, ResolvableEntry},
        ResolveRun,
    },
};

pub struct Planned<'a, D> {
    pub declared: &'a Spanned<D>,
    pub directory: RelativePath,
    pub key: String,
    pub held: Option<Entry>,
    pub lock: LockedOrPending<Entry>,
}

pub struct PlannedTarget<'a> {
    pub platforms: Vec<Platform>,
    pub uses: Vec<Planned<'a, Addon>>,
    pub includes: Vec<Planned<'a, Include>>,
    pub packages: Vec<Planned<'a, Package>>,
}

pub struct ResolvedEntries {
    pub uses: EntryResults<Entry>,
    pub includes: EntryResults<Entry>,
    pub packages: EntryResults<Entry>,
}

pub struct ResolvePlan<'a> {
    pub reuse: &'a LockfileReuse,
    held: LockedLines<'a>,
    pub uses: SharedEntries<AddonKey<'a>>,
    pub includes: SharedEntries<IncludeKey<'a>>,
    pub packages: SharedEntries<PackageKey<'a>>,
}

impl<'a> ResolvePlan<'a> {
    pub fn new(reuse: &'a LockfileReuse, held: LockedLines<'a>) -> Self {
        Self {
            reuse,
            held,
            uses: SharedEntries::new(),
            includes: SharedEntries::new(),
            packages: SharedEntries::new(),
        }
    }

    pub fn add_target(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        resolved: LockedPlatforms,
    ) -> Option<PlannedTarget<'a>> {
        if !resolved.failed {
            let platforms = resolved.platforms;

            return Some(PlannedTarget {
                uses: self.add_uses(index, target, &platforms),
                includes: self.add_includes(index, target, &platforms),
                packages: self.add_packages(index, target, &platforms),
                platforms,
            });
        }

        None
    }

    fn add_uses(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<Planned<'a, Addon>> {
        let uses = target.scope.addons().map(|(addon, folder)| {
            let held = self.held.addon(&addon.value, platforms);
            let key = addon.value.source.lock_key(platforms);
            let shared = AddonKey {
                declared: addon,
                key: key.clone(),
                platforms: platforms.to_vec(),
            };
            let reused = self.reuse.held(&addon.value, held.as_ref());

            Planned {
                declared: addon,
                directory: folder.clone(),
                key,
                lock: self.uses.add_unless_locked(index, shared, reused),
                held,
            }
        });

        uses.collect()
    }

    fn add_includes(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<Planned<'a, Include>> {
        let includes = target.scope.includes.iter().map(|include| {
            let held = self.held.include(&include.value, platforms).cloned();
            let reusable = self.reuse.held(&include.value, held.as_ref());
            let pack = include.value.pack();
            let is_local = matches!(pack.location(), Some(Location::Path(_)));
            let may_have_changed = is_local && self.reuse.resolves();
            let reused = reusable.clone().filter(|locked| {
                let mut looked_up = pack.excludes.iter().filter(|it| it.needs_lookup());

                !may_have_changed
                    && looked_up.all(|it| locked.input.contains_key(&it.lock_key(&[])))
            });
            let key = include.value.lock_key(platforms);
            let shared = IncludeKey {
                declared: include,
                key: key.clone(),
                platforms: platforms.to_vec(),
                held: reusable,
            };

            Planned {
                declared: include,
                directory: RelativePath::root(),
                key,
                lock: self.includes.add_unless_locked(index, shared, reused),
                held,
            }
        });

        includes.collect()
    }

    fn add_packages(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<Planned<'a, Package>> {
        let packages = target.scope.packages().map(|(declaration, folder)| {
            let package = &declaration.value;
            let held = self.held.package(package, platforms);
            let key = package.lock_key(platforms);
            let reuses = self.reuse.reuses(&package.name);
            let reused = held.clone().filter(|held| {
                reuses
                    && !package.reads_local_files()
                    && package
                        .inputs
                        .iter()
                        .all(|input| held.input.contains_key(&input.value.lock_key(platforms)))
            });
            let held_inputs = package.inputs.iter().map(|input| {
                let is_asked_again = !reuses || !input.value.source.is_pinned_by_lockfile();

                (!is_asked_again)
                    .then(|| self.held.package_input(&key, &input.value, platforms))
                    .flatten()
            });
            let shared = PackageKey {
                declared: declaration,
                key: key.clone(),
                platforms: platforms.to_vec(),
                held_inputs: held_inputs.collect(),
                is_written: held.is_some(),
                may_look_up: self.reuse.resolves(),
            };

            Planned {
                declared: declaration,
                directory: folder.clone(),
                key,
                lock: self.packages.add_unless_locked(index, shared, reused),
                held,
            }
        });

        packages.collect()
    }

    pub async fn resolve_entries(
        &self,
        resolve_run: &ResolveRun<'_>,
        failures: &mut Failures,
    ) -> ResolvedEntries {
        let limit = Semaphore::new(CONCURRENCY);
        let (uses, includes, packages) = tokio::join!(
            self.uses.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
            self.includes.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
            self.packages.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
        );

        ResolvedEntries {
            uses: self.uses.record_failures(uses, failures, AddonKey::name),
            includes: self
                .includes
                .record_failures(includes, failures, IncludeKey::name),
            packages: self
                .packages
                .record_failures(packages, failures, PackageKey::name),
        }
    }

    pub fn count_never_needed(&self) -> usize {
        self.uses.count_never_needed()
            + self.includes.count_never_needed()
            + self.packages.count_never_needed()
    }
}
