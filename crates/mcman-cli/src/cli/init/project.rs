use std::path::{Path, PathBuf};

use clap::Args;
use mcman_io::fs::{read_text_if_exists, write_atomically, FsError};
use mcman_ops::install::STATE_FILE_NAME;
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
pub struct InitProjectArgs {
    /// File or directory to write it to [default: ./mcman.kdl]
    pub path: Option<PathBuf>,
}

impl InitProjectArgs {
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

        let gitignore = path.with_file_name(".gitignore");
        if ignore_state_file(&gitignore).await? {
            println!("added {STATE_FILE_NAME} to {}", gitignore.display());
        }

        Ok(())
    }
}

async fn ignore_state_file(gitignore: &Path) -> Result<bool, FsError> {
    let existing = read_text_if_exists(gitignore).await?.unwrap_or_default();
    let already_ignored = existing
        .lines()
        .any(|line| line.trim().trim_start_matches('/') == STATE_FILE_NAME);

    if already_ignored {
        return Ok(false);
    }

    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let contents = format!("{existing}{separator}{STATE_FILE_NAME}\n");
    write_atomically(gitignore, contents.as_bytes()).await?;

    Ok(true)
}
