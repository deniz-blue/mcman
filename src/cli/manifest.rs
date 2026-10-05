use std::path::{Path, PathBuf};

use miette::{Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;

use crate::{cli::ManifestArgs, pipeline::Project};

pub const MANIFEST_NAME: &str = "mcman.kdl";

#[derive(Debug, Error, Diagnostic)]
pub enum ManifestLookupError {
    #[error("no `{MANIFEST_NAME}` found in `{}` or any directory above it", .from.display())]
    #[diagnostic(
        code(mcman::no_manifest),
        help("Run `mcman init` to create one, or name it with `-f`.")
    )]
    NotFound { from: PathBuf },

    #[error("`{}` already exists", .path.display())]
    #[diagnostic(code(mcman::manifest_exists))]
    AlreadyExists { path: PathBuf },
}

pub fn find_manifest(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_owned());
    }

    let from = std::env::current_dir().into_diagnostic()?;

    for directory in from.ancestors() {
        let candidate = directory.join(MANIFEST_NAME);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }

    Err(ManifestLookupError::NotFound { from }.into())
}

pub async fn load(args: &ManifestArgs) -> Result<Project> {
    Project::load(find_manifest(args.manifest.as_deref())?).await
}
