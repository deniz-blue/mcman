use mcman_model::{
    flat::FlatTarget,
    lockfile::{Entry, Lockfile},
    manifest::{EntryNodeKind, Include},
    platform::Platform,
    target::{ResolvedTarget, TargetEntry},
};

use crate::{
    error::ResolveError,
    jobs::{EntryResults, Failures, LockedOrPending},
    locking::LockKey,
    placement::Placement,
    reuse::EntryName,
    targets::plan::{Planned, PlannedTarget, ResolvedEntries},
};

pub(super) struct TargetLockBuilder<'a> {
    pub failures: &'a mut Failures,
    pub resolved_entries: &'a ResolvedEntries,
    pub lockfile: &'a mut Lockfile,
    pub target: usize,
}

impl TargetLockBuilder<'_> {
    pub fn build(mut self, target: &FlatTarget, planned: PlannedTarget<'_>) -> ResolvedTarget {
        let platforms = planned.platforms;
        let placement = Placement {
            platforms: &platforms,
            side: target.target.kind.side(),
        };
        self.lock_platforms(target, &platforms);
        let resolved = self.resolved_entries;
        let mut entries = Vec::new();

        for planned in planned.uses {
            let addon = &planned.declared.value;
            let Some(contents) = self.answer(planned.lock, planned.held, &resolved.uses) else {
                continue;
            };
            if addon.source.is_pinned_by_lockfile() {
                let stored = placement.stored_use(addon, &contents);
                self.lockfile.add(planned.key, stored);
            }
            entries.push(placement.used(addon, &planned.directory, contents));
        }
        for planned in planned.includes {
            entries.extend(self.included(&placement, planned));
        }
        for planned in planned.packages {
            let package = &planned.declared.value;
            let Some(contents) = self.answer(planned.lock, planned.held, &resolved.packages) else {
                continue;
            };
            let stored = placement.stored_package(package, &contents);
            self.lockfile.add(planned.key, stored);
            entries.push(placement.packaged(package, &planned.directory, contents));
        }

        ResolvedTarget {
            name: target.target.name.clone(),
            entries,
            platforms,
        }
    }

    fn lock_platforms(&mut self, target: &FlatTarget, platforms: &[Platform]) {
        let written = target
            .scope
            .platforms
            .iter()
            .map(|platform| &platform.value);

        for written in written.filter(|platform| platform.needs_lookup()) {
            if let Some(answer) = Platform::of_kind(platforms, written.kind) {
                let key = written.lock_key(platforms);
                self.lockfile.add(key, Entry::of_platform(answer));
            }
        }
    }

    fn included(
        &mut self,
        placement: &Placement<'_>,
        planned: Planned<'_, Include>,
    ) -> Vec<TargetEntry> {
        let include = &planned.declared.value;
        let results = &self.resolved_entries.includes;
        let Some(contents) = self.answer(planned.lock, planned.held, results) else {
            return Vec::new();
        };

        match placement.included(include, &contents) {
            Ok(entries) => {
                let stored = placement.stored_include(include, &contents);
                self.lockfile.add(planned.key, stored);
                entries
            }
            Err(source) => {
                let label = EntryNodeKind::Include.label(include);
                let error = ResolveError::provider(&label, planned.declared.span, source);
                let failure = self.failures.add(include.entry_name(), error);
                self.failures.hit(failure, self.target);
                Vec::new()
            }
        }
    }

    fn answer(
        &mut self,
        lock: LockedOrPending<Entry>,
        held: Option<Entry>,
        results: &EntryResults<Entry>,
    ) -> Option<Entry> {
        let shared_entry = match lock {
            LockedOrPending::Locked(locked) => return Some(locked),
            LockedOrPending::Pending(shared_entry) => shared_entry,
        };

        match &results[shared_entry] {
            None => held,
            Some(Ok(resolved)) => Some(resolved.clone()),
            Some(Err(failure)) => {
                self.failures.hit(*failure, self.target);
                held
            }
        }
    }
}
