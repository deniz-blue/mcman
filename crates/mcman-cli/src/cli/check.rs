use std::{collections::HashSet, fmt::Write, path::Path};

use clap::Args;
use mcman_ops::{
    check::{check_targets, CheckedTarget, Finding, Problem, Severity},
    project::TargetSelection,
};
use mcman_output::TaskReporter;
use miette::{miette, Result};

use crate::cli::{manifest::load, open_context, stdout::print_stdout, ManifestArgs};

#[derive(Debug, Args)]
pub struct CheckArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Targets to check [default: all]
    pub targets: Vec<String>,
}

impl CheckArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;
        let selection = TargetSelection::from_names(self.targets);
        let report = check_targets(&ctx, &project, &selection, &TaskReporter::open()).await?;
        let summary = Summary::of(&report.targets);

        print_stdout(&summary.listing)?;
        report.broken.into_result()?;

        match summary.errors {
            0 => print_stdout(&format!("{}\n", summary.counts())),
            _ => Err(miette!("{}", summary.counts())),
        }
    }
}

struct Summary {
    listing: String,
    errors: usize,
    warnings: usize,
}

impl Summary {
    fn of(targets: &[CheckedTarget]) -> Self {
        let mut groups: Vec<(Vec<&str>, &[Finding], String)> = Vec::new();

        for target in targets.iter().filter(|target| !target.findings.is_empty()) {
            let lines: String = target.findings.iter().map(line).collect();

            match groups.iter_mut().find(|(_, _, held)| *held == lines) {
                Some((names, _, _)) => names.push(&target.name),
                None => groups.push((vec![&target.name], &target.findings, lines)),
            }
        }

        let count = |severity| {
            groups
                .iter()
                .flat_map(|(_, findings, _)| findings.iter())
                .filter(|finding| finding.severity == severity)
                .map(cause)
                .collect::<HashSet<String>>()
                .len()
        };
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        let mut listing = String::new();
        for (names, _, lines) in &groups {
            let _ = writeln!(listing, "{}\n{lines}", names.join(", "));
        }

        Self {
            listing,
            errors,
            warnings,
        }
    }

    fn counts(&self) -> String {
        let counted = |count, word: &str| match count {
            0 => None,
            1 => Some(format!("1 {word}")),
            _ => Some(format!("{count} {word}s")),
        };
        let counts: Vec<String> = [
            counted(self.errors, "error"),
            counted(self.warnings, "warning"),
        ]
        .into_iter()
        .flatten()
        .collect();

        match counts.is_empty() {
            true => "Nothing wrong found.".to_owned(),
            false => counts.join(", "),
        }
    }
}

fn cause(finding: &Finding) -> String {
    match &finding.problem {
        Problem::MissingDependency { id, .. } => format!("missing {id}"),
        problem => problem.to_string(),
    }
}

fn line(finding: &Finding) -> String {
    let severity = match finding.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let fix = finding
        .fix
        .as_ref()
        .map(|fix| format!(" ({fix})"))
        .unwrap_or_default();

    format!("  {severity:<7}  {}{fix}\n", finding.problem)
}
