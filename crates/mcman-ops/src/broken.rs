use miette::{Diagnostic, NamedSource, Report, Result};
use thiserror::Error;

use crate::{project::TargetSelection, with_causes};

#[derive(Debug)]
pub struct BrokenEntry {
    pub targets: Vec<String>,
    pub error: Report,
}

#[derive(Debug, Default)]
pub struct BrokenEntries(Vec<BrokenEntry>);

#[derive(Debug, Error, Diagnostic)]
#[error("{} entries are broken", .0.len())]
#[diagnostic(code(mcman::broken_entries))]
struct SeveralBroken(#[related] Vec<Report>);

impl BrokenEntries {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn includes_target(&self, name: &str) -> bool {
        self.0
            .iter()
            .any(|entry| entry.targets.iter().any(|target| target == name))
    }

    pub fn targets(&self) -> Vec<&str> {
        let mut targets: Vec<&str> = Vec::new();
        for target in self.0.iter().flat_map(|entry| &entry.targets) {
            if !targets.contains(&target.as_str()) {
                targets.push(target);
            }
        }

        targets
    }

    pub(crate) fn add(&mut self, target: &str, error: Report) {
        let same = self
            .0
            .iter_mut()
            .find(|held| identity(&held.error) == identity(&error));

        match same {
            Some(held) => held.targets.push(target.to_owned()),
            None => self.0.push(BrokenEntry {
                targets: vec![target.to_owned()],
                error,
            }),
        }
    }

    pub(crate) fn with_source_code(self, source: &NamedSource<String>) -> Self {
        let entries = self.0.into_iter().map(|entry| BrokenEntry {
            error: entry.error.with_source_code(source.clone()),
            ..entry
        });

        Self(entries.collect())
    }

    pub(crate) fn push(&mut self, entry: BrokenEntry) {
        self.0.push(entry);
    }

    pub(crate) fn take_unasked(&mut self, asked_for: &TargetSelection) -> Vec<BrokenEntry> {
        let (asked, unasked) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|entry| entry.targets.iter().any(|name| asked_for.includes(name)));
        self.0 = asked;

        unasked
    }

    pub(crate) fn in_one_line(&self) -> String {
        let entries: Vec<String> = self.0.iter().map(|e| with_causes(&e.error)).collect();
        entries.join("; ")
    }

    pub fn into_result(self) -> Result<()> {
        let mut errors: Vec<Report> = self.0.into_iter().map(|entry| entry.error).collect();

        match errors.len() {
            0 => Ok(()),
            1 => Err(errors.remove(0)),
            _ => Err(SeveralBroken(errors).into()),
        }
    }
}

pub(crate) fn quoted(targets: &[impl std::fmt::Display]) -> String {
    let names: Vec<String> = targets.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

fn identity(error: &Report) -> (String, Vec<usize>) {
    let declared_at = error
        .labels()
        .into_iter()
        .flatten()
        .map(|label| label.offset())
        .collect();

    (with_causes(error), declared_at)
}
