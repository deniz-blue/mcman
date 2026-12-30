use std::{fmt::Write, path::Path};

use clap::Args;
use mcman_check::{report::check_targets, summary::CheckSummary};
use mcman_output::TaskReporter;
use mcman_resolve::selection::TargetSelection;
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
        let summary = CheckSummary::of(&report.targets);

        print_stdout(&listing(&summary))?;
        report.broken.into_all_errors()?;

        match summary.errors {
            0 => print_stdout(&format!("{}\n", summary.counts())),
            _ => Err(miette!("{}", summary.counts())),
        }
    }
}

fn listing(summary: &CheckSummary) -> String {
    let mut listing = String::new();

    for group in &summary.groups {
        let _ = writeln!(listing, "{}", group.targets.join(", "));
        for (severity, finding) in &group.findings {
            let _ = writeln!(listing, "  {:<7}  {finding}", severity.name());
        }
        listing.push('\n');
    }

    listing
}
