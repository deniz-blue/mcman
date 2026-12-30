use std::future::Future;

use futures::future::join_all;
use mcman_output::TaskHandle;
use tokio::sync::Semaphore;

use crate::resolve::{affected_targets::bracketed_unless_all, error::ResolveError};

pub(super) struct SharedEntries<Key>(Vec<SharedEntry<Key>>);

pub(super) struct SharedEntry<Key> {
    pub key: Key,
    pub targets: Vec<usize>,
    is_needed: bool,
}

pub(super) type EntryResults<R> = Vec<Option<Result<R, usize>>>;

pub(super) enum LockedOrPending<L> {
    Locked(L),
    Pending(usize),
}

pub struct Failure {
    pub name: String,
    pub error: ResolveError,
    pub targets: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Failures(Vec<Failure>);

impl Failures {
    pub fn add(&mut self, name: String, error: ResolveError) -> usize {
        self.0.push(Failure {
            name,
            error,
            targets: Vec::new(),
        });

        self.0.len() - 1
    }

    pub fn hit(&mut self, failure: usize, target: usize) {
        self.0[failure].targets.push(target);
    }

    pub fn name_of(&self, failure: usize) -> &str {
        &self.0[failure].name
    }

    pub fn names_of(&self, failed: &[usize]) -> Vec<String> {
        failed
            .iter()
            .map(|&failure| self.name_of(failure).to_owned())
            .collect()
    }

    pub fn into_hit(self) -> Vec<Failure> {
        let mut hit: Vec<Failure> = self
            .0
            .into_iter()
            .filter(|failure| !failure.targets.is_empty())
            .collect();
        hit.sort_by_key(|failure| failure.targets[0]);

        hit
    }
}

impl<Key: PartialEq> SharedEntries<Key> {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn add_unless_locked<L>(
        &mut self,
        target: usize,
        key: Key,
        locked: Option<L>,
    ) -> LockedOrPending<L> {
        let at = self.index_of(target, key);

        if let Some(locked) = locked {
            LockedOrPending::Locked(locked)
        } else {
            self.0[at].is_needed = true;
            LockedOrPending::Pending(at)
        }
    }

    fn index_of(&mut self, target: usize, key: Key) -> usize {
        let at = if let Some(at) = self
            .0
            .iter()
            .position(|shared_entry| shared_entry.key == key)
        {
            at
        } else {
            self.0.push(SharedEntry {
                key,
                targets: Vec::new(),
                is_needed: false,
            });
            self.0.len() - 1
        };
        let targets = &mut self.0[at].targets;
        if !targets.contains(&target) {
            targets.push(target);
        }

        at
    }

    pub fn get(&self, at: usize) -> &SharedEntry<Key> {
        &self.0[at]
    }

    pub fn count_never_needed(&self) -> usize {
        self.0
            .iter()
            .filter(|shared_entry| !shared_entry.is_needed)
            .count()
    }

    pub async fn run<'j, R, F>(
        &'j self,
        limit: &Semaphore,
        run: impl Fn(&'j SharedEntry<Key>) -> F,
    ) -> Vec<Option<Result<R, ResolveError>>>
    where
        F: Future<Output = Result<R, ResolveError>>,
    {
        let tasks = self.0.iter().map(|shared_entry| {
            let running = shared_entry.is_needed.then(|| run(shared_entry));
            async move {
                let running = running?;
                let _permit = limit.acquire().await.expect("never closed");

                Some(running.await)
            }
        });

        join_all(tasks).await
    }

    pub fn record_failures<R>(
        &self,
        results: Vec<Option<Result<R, ResolveError>>>,
        failures: &mut Failures,
        name_of: impl Fn(&Key) -> String,
    ) -> EntryResults<R> {
        results
            .into_iter()
            .zip(&self.0)
            .map(|(result, shared_entry)| {
                result.map(|result| {
                    result.map_err(|error| failures.add(name_of(&shared_entry.key), error))
                })
            })
            .collect()
    }
}

pub(super) struct EntryTasks<'a> {
    pub phase: &'a TaskHandle,
    pub targets: Vec<&'a str>,
}

impl EntryTasks<'_> {
    pub fn task_for(&self, name: impl Into<String>, targets: &[usize]) -> TaskHandle {
        let task = self.phase.task(name);
        let names: Vec<&str> = targets.iter().map(|&at| self.targets[at]).collect();
        if let Some(note) = bracketed_unless_all(&names, self.targets.len()) {
            task.annotate(note);
        }

        task
    }
}
