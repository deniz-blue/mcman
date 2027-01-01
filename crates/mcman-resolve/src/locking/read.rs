use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{Addon, PackageMeta},
    flat::FlatTarget,
    lockfile::{Entry, Locked, LockedAddon, LockedInclude, LockedPackage, LockedTarget, Lockfile},
    manifest::{Include, Package},
    platform::{Platform, PlatformKind},
};

use crate::{
    addon::ResolveAddon,
    locking::{key::LockKey, stored_kdl::stored_in},
};

#[derive(Clone, Copy)]
pub struct LockedLines<'a> {
    lockfile: &'a Lockfile,
}

impl<'a> LockedLines<'a> {
    pub fn of(lockfile: &'a Lockfile) -> Self {
        Self { lockfile }
    }

    pub fn platform(&self, written: &Platform, platforms: &[Platform]) -> Option<Platform> {
        if !written.needs_lookup() {
            return Some(written.clone());
        }

        Some(self.entry(written, platforms)?.platform(written))
    }

    pub fn addon(
        &self,
        addon: &Addon,
        directory: &RelativePath,
        platforms: &[Platform],
    ) -> Option<LockedAddon> {
        if !addon.source.is_pinned_by_lockfile() {
            return None;
        }
        let entry = self.entry(&addon.source, platforms)?;
        let resolved = entry.addon.clone().unwrap_or_else(|| addon.source.clone());
        let locked = Locked {
            line: addon.source.line(),
            packages: resolved.packages_from_lock(entry, platforms)?,
            resolved,
            directory: directory.clone(),
        };

        Some(locked.with_meta(&PackageMeta::from(&addon.meta)))
    }

    pub fn include(&self, include: &Include, platforms: &[Platform]) -> Option<LockedInclude> {
        let held: LockedInclude = stored_in(self.entry(include, platforms)?)?;

        Some(Locked {
            line: include.line(),
            ..held
        })
    }

    pub fn package(
        &self,
        package: &Package,
        directory: &RelativePath,
        platforms: &[Platform],
    ) -> Option<LockedPackage> {
        let held: LockedPackage = stored_in(self.entry(package, platforms)?)?;
        let placed = Locked {
            line: package.line(),
            directory: directory.clone(),
            ..held
        };

        Some(placed.with_meta(&PackageMeta::from(&package.meta)))
    }

    pub fn target(&self, flat: &FlatTarget) -> LockedTarget {
        let scope = &flat.scope;
        let written = scope.platforms.iter().map(|platform| &platform.value);
        let minecraft: Vec<Platform> = written
            .clone()
            .filter(|platform| platform.kind == PlatformKind::Minecraft)
            .filter_map(|platform| self.platform(platform, &[]))
            .collect();
        let platforms: Vec<Platform> = written
            .filter_map(|platform| self.platform(platform, &minecraft))
            .collect();
        let root = RelativePath::root();

        LockedTarget {
            name: flat.target.name.clone(),
            addons: scope
                .addons()
                .filter_map(|(addon, folder)| self.addon(&addon.value, folder, &platforms))
                .collect(),
            includes: scope
                .includes
                .iter()
                .filter_map(|include| self.include(&include.value, &platforms))
                .map(|include| Locked {
                    directory: root.clone(),
                    ..include
                })
                .collect(),
            packages: scope
                .packages()
                .filter_map(|(package, folder)| self.package(&package.value, folder, &platforms))
                .collect(),
            platforms,
        }
    }

    fn entry(&self, line: &impl LockKey, platforms: &[Platform]) -> Option<&'a Entry> {
        self.lockfile.entries.get(&line.lock_key(platforms))
    }
}
