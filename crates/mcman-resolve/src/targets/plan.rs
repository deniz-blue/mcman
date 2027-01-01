use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{AddonSource, PackageMeta},
    flat::FlatTarget,
    lockfile::{DeclaredPackage, Locked},
    manifest::{Include, IncludedFrom},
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

pub struct TargetEntry<D> {
    pub held: Option<Locked<D>>,
    pub lock: LockedOrPending<Locked<D>>,
    pub meta: Option<PackageMeta>,
    pub directory: RelativePath,
}

pub struct PlannedTarget {
    pub platforms: Vec<Platform>,
    pub addons: Vec<TargetEntry<AddonSource>>,
    pub includes: Vec<TargetEntry<Include>>,
    pub packages: Vec<TargetEntry<DeclaredPackage>>,
}

pub struct ResolvedEntries {
    pub addons: EntryResults<Locked<AddonSource>>,
    pub includes: EntryResults<Locked<Include>>,
    pub packages: EntryResults<Locked<DeclaredPackage>>,
}

pub struct ResolvePlan<'a> {
    pub reuse: &'a LockfileReuse,
    held: LockedLines<'a>,
    root: &'a RelativePath,
    pub addons: SharedEntries<AddonKey<'a>>,
    pub includes: SharedEntries<IncludeKey<'a>>,
    pub packages: SharedEntries<PackageKey<'a>>,
}

impl<'a> ResolvePlan<'a> {
    pub fn new(reuse: &'a LockfileReuse, held: LockedLines<'a>, root: &'a RelativePath) -> Self {
        Self {
            reuse,
            held,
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
        resolved: LockedPlatforms,
    ) -> Option<PlannedTarget> {
        if !resolved.failed {
            let platforms = resolved.platforms;

            return Some(PlannedTarget {
                addons: self.add_addons(index, target, &platforms),
                includes: self.add_includes(index, target, &platforms),
                packages: self.add_packages(index, target, &platforms),
                platforms,
            });
        }

        None
    }

    fn add_addons(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<AddonSource>> {
        let addons = target.scope.addons().map(|(addon, folder)| {
            let held = self.held.addon(&addon.value, folder, platforms);
            let key = AddonKey {
                declared: addon,
                key: addon.value.source.lock_key(platforms),
                platforms: platforms.to_vec(),
                folder,
            };
            let reused = self.reuse.held(&addon.value, held.as_ref());

            TargetEntry {
                held,
                lock: self.addons.add_unless_locked(index, key, reused),
                meta: Some(PackageMeta::from(&addon.meta)),
                directory: folder.clone(),
            }
        });

        addons.collect()
    }

    fn add_includes(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<Include>> {
        let includes = target.scope.includes.iter().map(|include| {
            let held = self.held.include(&include.value, platforms);
            let key = IncludeKey {
                declared: include,
                key: include.value.lock_key(platforms),
                platforms: match include.value.pack().from {
                    IncludedFrom::Use(_) => platforms.to_vec(),
                    IncludedFrom::Location(_) => Vec::new(),
                },
                folder: self.root,
            };
            let reused = self.reuse.held(&include.value, held.as_ref());

            TargetEntry {
                held,
                lock: self.includes.add_unless_locked(index, key, reused),
                meta: None,
                directory: self.root.clone(),
            }
        });

        includes.collect()
    }

    fn add_packages(
        &mut self,
        index: usize,
        target: &'a FlatTarget,
        platforms: &[Platform],
    ) -> Vec<TargetEntry<DeclaredPackage>> {
        let packages = target.scope.packages().map(|(declaration, folder)| {
            let requested = DeclaredPackage {
                name: declaration.name.clone(),
                declaration_hash: declaration.content_hash(),
            };
            let held = self.held.package(&declaration.value, folder, platforms);
            let reread = held.clone().filter(|_| {
                declaration.reads_local_files() && self.reuse.reuses(&declaration.name)
            });
            let reused = match reread {
                Some(_) => None,
                None => self.reuse.held(&declaration.value, held.as_ref()),
            };
            let key = PackageKey {
                declared: declaration,
                key: declaration.value.lock_key(platforms),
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
                directory: folder.clone(),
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
