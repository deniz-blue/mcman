use mcman_model::{
    flat::FlatTarget,
    lockfile::{Entry, Lockfile},
    manifest::{EntryNodeKind, Include},
    platform::Platform,
    target::{ResolvedTarget, TargetEntry},
};

use crate::{
    entry_converter::EntryConverter,
    error::ResolveError,
    jobs::{EntryResults, Failures, LockedOrPending},
    locking::LockKey,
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
        let converter = EntryConverter {
            platforms: &platforms,
            side: target.target.kind.side(),
        };
        self.lock_platforms(target, &platforms);
        let results = self.resolved_entries;
        let mut entries = Vec::new();

        for planned in planned.uses {
            let addon = &planned.declared.value;
            let Some(resolved) = self.answer(planned.lock, planned.held, &results.uses) else {
                continue;
            };
            if addon.source.is_pinned_by_lockfile() {
                let entry = converter.lockfile_entry_of_use(addon, &resolved);
                self.lockfile.add(planned.key, entry);
            }
            entries.push(converter.target_entry_of_use(addon, &planned.directory, resolved));
        }
        for planned in planned.includes {
            entries.extend(self.lock_include(&converter, planned));
        }
        for planned in planned.packages {
            let package = &planned.declared.value;
            let Some(resolved) = self.answer(planned.lock, planned.held, &results.packages) else {
                continue;
            };
            let entry = converter.lockfile_entry_of_package(package, &resolved);
            self.lockfile.add(planned.key, entry);
            entries.push(converter.target_entry_of_package(package, &planned.directory, resolved));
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
                self.lockfile.add(key, Entry::from(answer));
            }
        }
    }

    fn lock_include(
        &mut self,
        converter: &EntryConverter<'_>,
        planned: Planned<'_, Include>,
    ) -> Vec<TargetEntry> {
        let include = &planned.declared.value;
        let results = &self.resolved_entries.includes;
        let Some(resolved) = self.answer(planned.lock, planned.held, results) else {
            return Vec::new();
        };

        match converter.target_entries_of_include(include, &resolved) {
            Ok(entries) => {
                let entry = converter.lockfile_entry_of_include(include, &resolved);
                self.lockfile.add(planned.key, entry);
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
