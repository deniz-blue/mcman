use miette::{Diagnostic, NamedSource, Report, Result};
use reqwest::StatusCode;
use thiserror::Error;

use crate::resolve::{affected_targets::after_a_warning, selection::TargetSelection};

#[derive(Debug)]
pub struct BrokenEntry {
    pub name: String,
    pub targets: Vec<String>,
    pub error: Report,
}

#[derive(Debug, Default)]
pub struct BrokenEntries(Vec<BrokenEntry>);

impl BrokenEntry {
    pub(crate) fn warning(&self, target_count: usize) -> String {
        let users: Vec<&str> = self.targets.iter().map(String::as_str).collect();

        format!(
            "broken entry: {}{}",
            with_causes(&self.error),
            after_a_warning(&users, target_count)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlockedEntry {
    pub name: String,
    pub reason: String,
    pub help: Option<String>,
}

#[derive(Debug, Error, Diagnostic)]
#[error("{} things failed", .0.len())]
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

    pub(crate) fn add(&mut self, name: String, targets: Vec<String>, error: Report) {
        let same = self
            .0
            .iter_mut()
            .find(|held| identity(&held.error) == identity(&error));

        match same {
            Some(held) => held.targets.extend(targets),
            None => self.0.push(BrokenEntry {
                name,
                targets,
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

    pub(crate) fn push_target(&mut self, target: &str, failed_to: &str, error: Report) {
        self.push(BrokenEntry {
            name: target.to_owned(),
            targets: vec![target.to_owned()],
            error: error.wrap_err(format!("could not {failed_to} `{target}`")),
        });
    }

    pub(crate) fn take_unasked(&mut self, asked_for: &TargetSelection) -> Vec<BrokenEntry> {
        let (asked, unasked) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|entry| entry.targets.iter().any(|name| asked_for.includes(name)));
        self.0 = asked;

        unasked
    }

    pub(crate) fn unlocked(&self) -> Vec<UnlockedEntry> {
        self.0
            .iter()
            .map(|entry| UnlockedEntry {
                name: entry.name.clone(),
                reason: root_cause(&entry.error),
                help: deepest_help(&entry.error),
            })
            .collect()
    }

    pub(crate) fn into_first_result(self) -> Result<()> {
        match self.0.into_iter().next() {
            Some(entry) => Err(entry.error),
            None => Ok(()),
        }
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

fn root_cause(error: &Report) -> String {
    if let Some(status) = error.chain().find_map(http_status) {
        return status.to_string();
    }
    let root = error.chain().last().map(ToString::to_string);
    let root = root.unwrap_or_default();

    match root.split_once(" (os error ") {
        Some((described, _)) => described.to_owned(),
        None => root,
    }
}

fn http_status(cause: &(dyn std::error::Error + 'static)) -> Option<StatusCode> {
    match cause.downcast_ref::<reqwest_middleware::Error>() {
        Some(error) => error.status(),
        None => cause.downcast_ref::<reqwest::Error>()?.status(),
    }
}

fn deepest_help(error: &Report) -> Option<String> {
    let outermost: &dyn Diagnostic = error.as_ref();

    std::iter::successors(Some(outermost), |held| held.diagnostic_source())
        .filter_map(Diagnostic::help)
        .map(|help| help.to_string())
        .last()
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

pub(crate) fn with_causes(report: &miette::Report) -> String {
    let causes: Vec<String> = report.chain().map(ToString::to_string).collect();
    causes.join(": ")
}
