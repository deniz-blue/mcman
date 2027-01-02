use std::sync::Arc;

use crate::{error::ResolveError, reuse::EntryName};

pub struct Failure {
    pub name: String,
    pub error: ResolveError,
    pub targets: Vec<usize>,
}

#[derive(Default)]
pub struct Failures(Vec<(String, Arc<ResolveError>, Vec<usize>)>);

impl Failures {
    pub fn record(
        &mut self,
        entry: &impl EntryName,
        error: Option<Arc<ResolveError>>,
        target: usize,
    ) {
        if let Some(error) = error {
            self.hit(entry.entry_name(), error, target);
        }
    }

    pub fn hit(&mut self, name: impl Into<String>, error: Arc<ResolveError>, target: usize) {
        let known = self
            .0
            .iter_mut()
            .find(|(_, known, _)| Arc::ptr_eq(known, &error));
        match known {
            Some((_, _, targets)) => targets.push(target),
            None => self.0.push((name.into(), error, vec![target])),
        }
    }

    pub fn into_vec(self) -> Vec<Failure> {
        let failures = self.0.into_iter().map(|(name, error, targets)| Failure {
            name,
            error: Arc::into_inner(error).expect("the results it was shared from are dropped"),
            targets,
        });

        failures.collect()
    }
}
