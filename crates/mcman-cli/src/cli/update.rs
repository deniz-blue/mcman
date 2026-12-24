use std::path::Path;

use clap::Args;
use mcman_ops::{project::update_lockfile, resolve::LockfileReuse};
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

        let reuse = match self.entries.is_empty() {
            true => LockfileReuse::Never,
            false => LockfileReuse::Except(self.entries),
        };

        let reporter = TaskReporter::open();
        let broken = update_lockfile(&ctx, &project, &reuse, &reporter)
            .await?
            .broken;
        if !broken.is_empty() {
            reporter.warn("the broken entries keep what mcman.lock had for them");
        }

        broken.into_result()
    }
}
