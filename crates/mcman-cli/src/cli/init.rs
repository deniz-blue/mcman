use std::path::PathBuf;

use clap::Args;
use miette::{Diagnostic, IntoDiagnostic, Result, WrapErr};
use thiserror::Error;

use crate::cli::manifest::MANIFEST_NAME;

const INIT_TEMPLATE: &str = r#"target smp

platform minecraft version="1.21.1"
platform paper

dir plugins {
    use modrinth luckperms
}
"#;

#[derive(Debug, Error, Diagnostic)]
#[error("`{}` already exists", .path.display())]
#[diagnostic(code(mcman::manifest_exists))]
struct ManifestExists {
    path: PathBuf,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// File or directory to write it to [default: ./mcman.kdl]
    pub path: Option<PathBuf>,
}

impl InitArgs {
    pub async fn run(self) -> Result<()> {
        let path = match self.path {
            Some(path) if path.is_dir() => path.join(MANIFEST_NAME),
            Some(path) => path,
            None => PathBuf::from(MANIFEST_NAME),
        };

        if path.exists() {
            return Err(ManifestExists { path }.into());
        }

        tokio::fs::write(&path, INIT_TEMPLATE)
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("writing {}", path.display()))?;

        println!("wrote {}", path.display());
        Ok(())
    }
}
