use mcman_model::{
    flat::FlatTarget,
    lockfile::{Entry, LockedTarget, Lockfile},
    manifest::EntryNodeKind,
    platform::Platform,
};

use crate::{
    broken::BrokenEntries,
    locking::{key::LockKey, stored_kdl::entry_of_stored},
    project::Project,
    targets::find_locked,
};

#[derive(Default)]
pub struct LockfileWriter(Lockfile);

impl LockfileWriter {
    pub fn written(
        project: &Project,
        targets: &[LockedTarget],
        broken: &BrokenEntries,
        held: Lockfile,
    ) -> Lockfile {
        let mut writer = Self::default();
        for locked in targets {
            let declared = &project.flat.targets;
            if let Some(flat) = declared.iter().find(|flat| flat.target.name == locked.name) {
                writer.add_target(flat, locked);
            }
        }
        if !broken.is_empty() {
            for (key, entry) in held.entries {
                writer.add(key, entry);
            }
        }

        writer.0
    }

    fn add_target(&mut self, flat: &FlatTarget, locked: &LockedTarget) {
        let platforms = &locked.platforms;
        let written = flat.scope.platforms.iter().map(|platform| &platform.value);

        for written in written.filter(|platform| platform.needs_lookup()) {
            if let Some(answer) = Platform::of_kind(platforms, written.kind) {
                self.add(written.lock_key(platforms), Entry::of_platform(answer));
            }
        }
        for (addon, directory) in flat.scope.addons() {
            let source = &addon.value.source;
            if !source.is_pinned_by_lockfile() {
                continue;
            }
            let line = source.line();
            if let Some(held) = find_locked(&locked.addons, &line, directory) {
                let exact = (held.resolved.line() != line).then(|| held.resolved.clone());
                let entry = Entry::of_packages(exact, &held.packages);
                self.add(source.lock_key(platforms), entry);
            }
        }
        for include in &flat.scope.includes {
            let line = include.value.line();
            let held = locked.includes.iter().find(|held| held.line == line);
            if let Some(held) = held {
                let entry = entry_of_stored(held, EntryNodeKind::Include.node_name());
                self.add(include.value.lock_key(platforms), entry);
            }
        }
        for (package, directory) in flat.scope.packages() {
            let line = package.value.line();
            if let Some(held) = find_locked(&locked.packages, &line, directory) {
                let unplaced = held.clone().with_meta(&Default::default());
                let entry = entry_of_stored(&unplaced, EntryNodeKind::Package.node_name());
                self.add(package.value.lock_key(platforms), entry);
            }
        }
    }

    fn add(&mut self, key: String, entry: Entry) {
        self.0.entries.entry(key).or_insert(entry);
    }
}
