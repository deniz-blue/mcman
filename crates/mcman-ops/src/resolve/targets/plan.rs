use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{AddonSource, PackageMeta},
    flat::FlatTarget,
    lockfile::{DeclaredPackage, Locked, LockedInclude, LockedTarget},
    manifest::{Include, IncludedFrom},
    platform::Platform,
    satisfies::Satisfies,
};
use tokio::sync::Semaphore;

use crate::{
    context::CONCURRENCY,
    resolve::{
        jobs::{EntryResults, Failures, LockedOrPending, SharedEntries},
        platform::LockedPlatforms,
        reuse::EntryName,
        targets::{
            entry::{AddonKey, IncludeKey, PackageKey, ResolvableEntry},
            find_locked, ResolveRun,
        },
        LockfileReuse,
    },
};

pub(super) struct TargetEntry<D> {
    pub held: Option<Locked<D>>,
    pub lock: LockedOrPending<Locked<D>>,
    pub meta: Option<PackageMeta>,
}

pub(super) struct PlannedTarget {
    pub platforms: Vec<Platform>,
    pub is_reusable: bool,
    pub failed: Vec<usize>,
    pub addons: Vec<TargetEntry<AddonSource>>,
    pub includes: Vec<TargetEntry<Include>>,
    pub packages: Vec<TargetEntry<DeclaredPackage>>,
}

pub(super) struct ResolvedEntries {
    pub addons: EntryResults<Locked<AddonSource>>,
    pub includes: EntryResults<Locked<Include>>,
    pub packages: EntryResults<Locked<DeclaredPackage>>,
}

pub(super) struct ResolvePlan<'a> {
    pub reuse: &'a LockfileReuse,
    root: &'a RelativePath,
    pub addons: SharedEntries<AddonKey<'a>>,
    pub includes: SharedEntries<IncludeKey<'a>>,
    pub packages: SharedEntries<PackageKey<'a>>,
}

impl<'a> ResolvePlan<'a> {
    pub fn new(reuse: &'a LockfileReuse, root: &'a RelativePath) -> Self {
        Self {
            reuse,
            root,
            addons: SharedEntries::new(),
            includes: SharedEntries::new(),
            packages: SharedEntries::new(),
        }
    }

    pub fn add_target(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        held: Option<&LockedTarget>,
        resolved: LockedPlatforms,
    ) -> Result<PlannedTarget, Vec<usize>> {
        if !resolved.failed.is_empty() && self.reuse.resolves() {
            return Err(resolved.failed);
        }
        let platforms = match held {
            _ if resolved.failed.is_empty() => resolved.platforms,
            Some(held) => held.platforms.clone(),
            None => Vec::new(),
        };
        let reusable = held.filter(|held| !self.reuse.resolves() || held.platforms == platforms);
        let empty = LockedTarget::default();
        let held = reusable.unwrap_or(&empty);

        Ok(PlannedTarget {
            addons: self.add_addons(index, target, held, &platforms),
            includes: self.add_includes(index, target, held, &platforms),
            packages: self.add_packages(index, target, held, &platforms),
            is_reusable: reusable.is_some(),
            failed: resolved.failed,
            platforms,
        })
    }

    fn add_addons(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        held: &LockedTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<AddonSource>> {
        let addons = target.scope.addons().map(|(addon, folder)| {
            let meta = PackageMeta::from(&addon.meta);
            let held = find_locked(&held.addons, &addon.source, folder)
                .map(|held| held.clone().with_meta(&meta));
            let key = AddonKey {
                declared: addon,
                platforms: platforms.to_vec(),
                folder,
            };
            let reused = addon
                .source
                .is_pinned_by_lockfile()
                .then(|| self.reuse.held(&addon.value, held.as_ref()))
                .flatten();

            TargetEntry {
                held,
                lock: self.addons.add_unless_locked(index, key, reused),
                meta: Some(meta),
            }
        });

        addons.collect()
    }

    fn add_includes(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        held: &LockedTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<Include>> {
        let includes = target.scope.includes.iter().map(|include| {
            let locked_use = locked_use_of(&held.includes, &include.value)
                .filter(|_| self.reuse.reuses(&include.value.entry_name()));
            let held = find_locked(&held.includes, &include.value, self.root).cloned();
            let key = IncludeKey {
                declared: include,
                side: target.target.kind.side(),
                platforms: match include.value.pack().from {
                    IncludedFrom::Use(_) => platforms.to_vec(),
                    IncludedFrom::Location(_) => Vec::new(),
                },
                locked_use,
                folder: self.root,
            };
            let reused = self.reuse.held(&include.value, held.as_ref());

            TargetEntry {
                held,
                lock: self.includes.add_unless_locked(index, key, reused),
                meta: None,
            }
        });

        includes.collect()
    }

    fn add_packages(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        held: &LockedTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<DeclaredPackage>> {
        let packages = target.scope.packages().map(|(declaration, folder)| {
            let requested = DeclaredPackage {
                name: declaration.name.clone(),
                declaration_hash: declaration.content_hash(),
            };
            let held = find_locked(&held.packages, &requested, folder).cloned();
            let reread = held.clone().filter(|_| {
                declaration.reads_local_files() && self.reuse.reuses(&declaration.name)
            });
            let reused = match reread {
                Some(_) => None,
                None => self.reuse.held(&declaration.value, held.as_ref()),
            };
            let key = PackageKey {
                declared: declaration,
                requested,
                platforms: platforms.to_vec(),
                folder,
                reread,
                recipe_may_change: self.reuse.resolves(),
            };

            TargetEntry {
                held,
                lock: self.packages.add_unless_locked(index, key, reused),
                meta: Some(PackageMeta::from(&declaration.meta)),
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
        let (addons, includes, packages) = tokio::join!(
            self.addons.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
            self.includes.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
            self.packages.run(&limit, |shared_entry| resolve_run
                .resolve_shared(shared_entry)),
        );

        ResolvedEntries {
            addons: self
                .addons
                .record_failures(addons, failures, AddonKey::name),
            includes: self
                .includes
                .record_failures(includes, failures, IncludeKey::name),
            packages: self
                .packages
                .record_failures(packages, failures, PackageKey::name),
        }
    }

    pub fn count_never_needed(&self) -> usize {
        self.addons.count_never_needed()
            + self.includes.count_never_needed()
            + self.packages.count_never_needed()
    }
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
