use std::path::Path;

use clap::Args;
use mcman_ops::project::targets;
use mcman_output::TaskReporter;
use mcman_resolve::{reuse::LockfileReuse, selection::TargetSelection};
use miette::Result;

use crate::cli::{manifest::load, open_context, ManifestArgs};

#[derive(Debug, Args)]
pub struct BuildArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Fail if mcman.lock would change, useful in CI
    #[arg(long)]
    pub locked: bool,
    /// Targets to build [default: all]
    pub targets: Vec<String>,
}

impl BuildArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;

        let reuse = if self.locked {
            LockfileReuse::Only
        } else {
            LockfileReuse::Prefer
        };
        let selection = TargetSelection::from_names(self.targets);

        targets::build(&ctx, &project, &selection, &reuse, &TaskReporter::open())
            .await
            .map(drop)
    }
}
