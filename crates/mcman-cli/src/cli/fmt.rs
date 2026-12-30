use std::path::PathBuf;

use clap::Args;
use mcman_ops::editing::{formatting::plan_formatting, save::write_changes};
use miette::{Diagnostic, Result};
use thiserror::Error;

use crate::cli::{manifest::find_manifest, ManifestArgs};

#[derive(Debug, Args)]
pub struct FmtArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Files to format instead of the manifest
    #[arg(conflicts_with = "manifest")]
    pub files: Vec<PathBuf>,
    /// Change nothing, and fail if a file is not formatted
    #[arg(long)]
    pub check: bool,
}

#[derive(Debug, Error, Diagnostic)]
#[error("not formatted: {0}")]
#[diagnostic(
    code(mcman::not_formatted),
    help("Run it again without `--check` to format.")
)]
struct NotFormatted(String);

impl FmtArgs {
    pub async fn run(self) -> Result<()> {
        let files = if self.files.is_empty() {
            vec![find_manifest(self.manifest.manifest.as_deref())?]
        } else {
            self.files
        };
        let changes = plan_formatting(files).await?;

        if !self.check {
            return write_changes(&changes).await;
        }
        let unformatted: Vec<String> = changes
            .iter()
            .map(|change| change.path.display().to_string())
            .collect();

        if unformatted.is_empty() {
            Ok(())
        } else {
            Err(NotFormatted(unformatted.join(", ")).into())
        }
    }
}
