use std::path::{Path, PathBuf};

use clap::Args;
use mcman_io::{
    fs::{read_text_if_exists, write_atomically, FsError},
    location::Location,
};
use mcman_ops::{
    install::STATE_FILE_NAME,
    project::{manifest_from_pack, LOOSE_FILES_FOLDERS},
};
use mcman_output::TaskReporter;
use miette::{Diagnostic, IntoDiagnostic, Result};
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
    /// Folder to write mcman.kdl in, or a file name ending in .kdl [default: .]
    pub path: Option<PathBuf>,

    /// A packwiz pack.toml, a packweave modpack.json or an mrpack, as a path or url, to list in the manifest
    #[arg(long)]
    pub from: Option<String>,
}

impl InitProjectArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let path = manifest_path_for(self.path);

        if path.exists() {
            return Err(ManifestExists { path }.into());
        }

        let contents = match &self.from {
            Some(pack) => manifest_of_pack(store, &path, pack).await?,
            None => INIT_TEMPLATE.to_owned(),
        };

        write_atomically(&path, contents.as_bytes()).await?;

        println!("wrote {}", path.display());

        let gitignore = path.with_file_name(".gitignore");
        if ignore_state_file(&gitignore).await? {
            println!("added {STATE_FILE_NAME} to {}", gitignore.display());
        }

        Ok(())
    }
}

fn manifest_path_for(argument: Option<PathBuf>) -> PathBuf {
    match argument {
        Some(file) if file.extension().is_some_and(|extension| extension == "kdl") => file,
        Some(folder) => folder.join(MANIFEST_NAME),
        None => PathBuf::from(MANIFEST_NAME),
    }
}

async fn manifest_of_pack(store: Option<&Path>, manifest: &Path, pack: &str) -> Result<String> {
    for folder in LOOSE_FILES_FOLDERS {
        let path = manifest.with_file_name(folder);
        if path.exists() {
            return Err(ManifestExists { path }.into());
        }
    }

    let ctx = open_context(store).await?;
    let manifest_location = Location::Path(std::path::absolute(manifest).into_diagnostic()?);
    let pack = Location::relative_to_working_directory(pack)?;
    let reporter = TaskReporter::open();
    let converted =
        manifest_from_pack(&ctx, &manifest_location, &pack, &reporter.task("Reading")).await?;

    for file in &converted.loose_files {
        let destination = manifest.with_file_name(file.path.as_path());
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
