use mcman_model::{
    flat::FlatTarget,
    lockfile::{Locked, LockedTarget},
};

use crate::resolve::{
    error::ResolveError,
    jobs::{EntryResults, Failures, LockedOrPending, SharedEntries},
    targets::{
        entry::ResolvableEntry,
        plan::{PlannedTarget, ResolvePlan, ResolvedEntries, TargetEntry},
        TargetResolution,
    },
};

pub(super) struct TargetLockBuilder<'a> {
    pub failures: &'a mut Failures,
    pub resolve_plan: &'a ResolvePlan<'a>,
    pub resolved_entries: &'a ResolvedEntries,
    pub target: usize,
    pub failed: Vec<usize>,
}

impl TargetLockBuilder<'_> {
    pub fn build(
        mut self,
        target: &FlatTarget,
        locked: Option<&LockedTarget>,
        planned: Result<PlannedTarget, Vec<usize>>,
    ) -> TargetResolution {
        let planned = match planned {
            Ok(planned) => planned,
            Err(stopped_by) => {
                return TargetResolution {
                    lock: locked.cloned(),
                    failed: self.failures.names_of(&stopped_by),
                };
            }
        };
        self.failed = planned.failed;
        let (resolve_plan, resolved_entries) = (self.resolve_plan, self.resolved_entries);
        let resolved = LockedTarget {
            name: target.target.name.clone(),
            kind: target.target.kind,
            platforms: planned.platforms,
            addons: self.locked_entries(
                planned.addons,
                &resolve_plan.addons,
                &resolved_entries.addons,
            ),
            includes: self.locked_entries(
                planned.includes,
                &resolve_plan.includes,
                &resolved_entries.includes,
            ),
            packages: self.locked_entries(
                planned.packages,
                &resolve_plan.packages,
                &resolved_entries.packages,
            ),
            meta: target.scope.meta.clone(),
        };
        let failed = self.failures.names_of(&self.failed);
        let lock = match locked {
            Some(locked) if !planned.is_reusable && !failed.is_empty() => locked.clone(),
            _ => resolved,
        };

        TargetResolution {
            lock: Some(lock),
            failed,
        }
    }

    fn locked_entries<K: ResolvableEntry>(
        &mut self,
        target_entries: Vec<TargetEntry<K::Resolved>>,
        shared_entries: &SharedEntries<K>,
        results: &EntryResults<Locked<K::Resolved>>,
    ) -> Vec<Locked<K::Resolved>> {
        target_entries
            .into_iter()
            .filter_map(|target_entry| self.locked_entry(target_entry, shared_entries, results))
            .collect()
    }

    fn locked_entry<K: ResolvableEntry>(
        &mut self,
        target_entry: TargetEntry<K::Resolved>,
        shared_entries: &SharedEntries<K>,
        results: &EntryResults<Locked<K::Resolved>>,
    ) -> Option<Locked<K::Resolved>> {
        let TargetEntry { held, lock, meta } = target_entry;
        let with_meta = |locked: Locked<K::Resolved>| match &meta {
            Some(meta) => locked.with_meta(meta),
            None => locked,
        };
        let held = held.map(with_meta);
        let shared_entry = match lock {
            LockedOrPending::Locked(locked) => return Some(with_meta(locked)),
            LockedOrPending::Pending(shared_entry) => shared_entry,
        };
        let failure = match &results[shared_entry] {
            None => return held,
            Some(Err(failure)) => *failure,
            Some(Ok(resolved)) => {
                let now = with_meta(resolved.clone());
                let key = &shared_entries.get(shared_entry).key;
                let may_differ = !key.reads_local_files() || self.resolve_plan.reuse.resolves();
                if may_differ || held.as_ref() == Some(&now) {
                    return Some(now);
                }
                let error = ResolveError::not_locked(&key.label(), key.span());
                self.failures.add(key.name(), error)
            }
        };
        self.failures.hit(failure, self.target);
        self.failed.push(failure);

        held
    }
}
