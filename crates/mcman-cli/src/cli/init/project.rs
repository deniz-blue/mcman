use std::path::{Path, PathBuf};

use clap::Args;
use mcman_io::{
    fs::{read_text_if_exists, write_atomically, FsError},
    location::Location,
};
use mcman_ops::{
    install::STATE_FILE_NAME,
    project::{manifest_from_pack, LOOSE_FILES_FOLDER},
};
use mcman_output::TaskReporter;
use miette::{Diagnostic, IntoDiagnostic, Result, WrapErr};
use thiserror::Error;

use crate::cli::{manifest::MANIFEST_NAME, open_context};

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

    /// A packwiz pack.toml or an mrpack, as a path or url, to list in the manifest
    #[arg(long)]
    pub from: Option<String>,
}

impl InitProjectArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let path = match self.path {
            Some(path) if path.is_dir() => path.join(MANIFEST_NAME),
            Some(path) => path,
            None => PathBuf::from(MANIFEST_NAME),
        };

        if path.exists() {
            return Err(ManifestExists { path }.into());
        }

        let contents = match &self.from {
            Some(pack) => manifest_of_pack(store, &path, pack).await?,
            None => INIT_TEMPLATE.to_owned(),
        };

        tokio::fs::write(&path, contents)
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

async fn manifest_of_pack(store: Option<&Path>, manifest: &Path, pack: &str) -> Result<String> {
    let loose_files = manifest.with_file_name(LOOSE_FILES_FOLDER);
    if loose_files.exists() {
        return Err(ManifestExists { path: loose_files }.into());
    }

    let ctx = open_context(store).await?;
    let manifest_location = Location::Path(std::path::absolute(manifest).into_diagnostic()?);
    let pack = manifest_location.join(pack)?;
    let reporter = TaskReporter::open();
    let converted =
        manifest_from_pack(&ctx, &manifest_location, &pack, &reporter.task("Reading")).await?;

    for file in &converted.loose_files {
        let destination = loose_files.join(file.path.as_path());
        ctx.store
            .objects()
            .copy(&file.object.key, &destination)
            .await?;
    }

    Ok(converted.manifest)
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
