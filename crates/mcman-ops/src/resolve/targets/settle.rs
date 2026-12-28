use mcman_model::{
    flat::FlatTarget,
    lockfile::{Locked, LockedTarget},
};

use crate::resolve::{
    jobs::{Failures, Jobs, Outcomes, Planned},
    targets::{
        entry::DeclaredEntry,
        plan::{Fetched, Plan, PlannedTarget, Wanted},
        TargetResolution,
    },
    ResolveError,
};

/// puts one target's lock together from what was reused and what its jobs found
pub(super) struct Settling<'a> {
    pub failures: &'a mut Failures,
    pub plan: &'a Plan<'a>,
    pub fetched: &'a Fetched,
    pub target: usize,
    pub failed: Vec<usize>,
}

impl Settling<'_> {
    pub fn target(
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
        let (plan, fetched) = (self.plan, self.fetched);
        let resolved = LockedTarget {
            name: target.target.name.clone(),
            kind: target.target.kind,
            platforms: planned.platforms,
            addons: self.entries(planned.addons, &plan.addons, &fetched.addons),
            includes: self.entries(planned.includes, &plan.includes, &fetched.includes),
            packages: self.entries(planned.packages, &plan.packages, &fetched.packages),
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

    fn entries<K: DeclaredEntry>(
        &mut self,
        wanted: Vec<Wanted<K::Resolved>>,
        jobs: &Jobs<K>,
        outcomes: &Outcomes<Locked<K::Resolved>>,
    ) -> Vec<Locked<K::Resolved>> {
        wanted
            .into_iter()
            .filter_map(|wanted| self.entry(wanted, jobs, outcomes))
            .collect()
    }

    fn entry<K: DeclaredEntry>(
        &mut self,
        wanted: Wanted<K::Resolved>,
        jobs: &Jobs<K>,
        outcomes: &Outcomes<Locked<K::Resolved>>,
    ) -> Option<Locked<K::Resolved>> {
        let Wanted { held, source, meta } = wanted;
        let with_meta = |locked: Locked<K::Resolved>| match &meta {
            Some(meta) => locked.with_meta(meta),
            None => locked,
        };
        let held = held.map(with_meta);
        let job = match source {
            Planned::Locked(locked) => return Some(with_meta(locked)),
            Planned::Job(job) => job,
        };
        let failure = match &outcomes[job] {
            None => return held,
            Some(Err(failure)) => *failure,
            Some(Ok(found)) => {
                let now = with_meta(found.clone());
                let key = &jobs.get(job).key;
                let may_differ = !key.reads_local_files() || self.plan.reuse.resolves();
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
