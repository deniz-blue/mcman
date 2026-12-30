use std::path::Path;

use clap::Args;
use mcman_ops::resolve::{reuse::LockfileReuse, update::update_lockfile};
use mcman_output::TaskReporter;
use miette::Result;

use crate::cli::{manifest::load, open_context, ManifestArgs};

#[derive(Debug, Args)]
pub struct UpdateArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Addons to update [default: all]
    pub entries: Vec<String>,
}

impl UpdateArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;

        let reuse = if self.entries.is_empty() {
            LockfileReuse::Never
        } else {
            LockfileReuse::Except(self.entries)
        };

        let reporter = TaskReporter::open();
        let broken = update_lockfile(&ctx, &project, &reuse, &reporter)
            .await?
            .broken;
        if !broken.is_empty() {
            reporter.warn("the broken entries keep what mcman.lock had for them");
        }

        broken.into_all_errors()
    }
}
