use std::path::Path;

use mcman_io::{
    fs::{is_executable, make_executable, metadata_if_exists},
    location::Location,
};
use mcman_model::package::{source::PinnedInput, ResolvedPackage, ResolvedPackageHash};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, Diagnostic, Result};
use thiserror::Error;

use crate::{
    context::AppContext,
    package_cache::{
        build::{fetch_git, run_build, BuildLog, ExecuteError},
        download::{download_object, find_or_copy_into_store},
        ObjectFile,
    },
};

#[derive(Debug, Error, Diagnostic)]
#[error("building `{label}`")]
struct BuildError {
    label: String,
    #[source]
    #[diagnostic_source]
    source: ExecuteError,
}

impl BuildError {
    fn of(label: &str, source: ExecuteError) -> Self {
        Self {
            label: label.to_owned(),
            source,
        }
    }
}

pub async fn build_in_workspace(
    ctx: &AppContext,
    manifest: &Location,
    label: &str,
    id: &ResolvedPackageHash,
    package: &ResolvedPackage,
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let workspace = ctx.store.tmp()?;
    let mut log = BuildLog::new(ctx.store.packages().log_path(&id.0));
    fetch_inputs(
        ctx,
        manifest,
        label,
        package,
        workspace.path(),
        &mut log,
        &task,
    )
    .await?;

    if let Some(build) = &package.recipe.build {
        run_build(build, workspace.path(), &mut log, &task)
            .await
            .map_err(|source| BuildError::of(label, source))?;
    }

    let files = store_artifacts(ctx, label, package, workspace.path()).await?;
    let size: u64 = files.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Built, Some(Amount::Bytes(size)));

    Ok(files)
}

async fn fetch_inputs(
    ctx: &AppContext,
    manifest: &Location,
    label: &str,
    package: &ResolvedPackage,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<()> {
    for input in &package.inputs {
        match input {
            PinnedInput::Download(download) => {
                let object = download_object(ctx, download, parent).await?;
                ctx.store
                    .objects()
                    .copy(&object.key, &workspace.join(&download.path))
                    .await?;
            }
            PinnedInput::Git(git) => {
                fetch_git(git, workspace, log, parent)
                    .await
                    .map_err(|source| BuildError::of(label, source))?;
            }
            PinnedInput::Folder(folder) => {
                for file in &folder.files {
                    let source = manifest.join(&folder.location_of(file))?;
                    let object =
                        find_or_copy_into_store(ctx, &source, Some(&file.checksums)).await?;
                    let destination = workspace.join(&file.destination);
                    ctx.store.objects().copy(&object.key, &destination).await?;

                    if file.executable {
                        make_executable(&destination).await?;
                    }
                }
            }
            PinnedInput::Archive(archive) => bail!(
                "`{label}` takes the archive {}, which a package with a `build` or a `git` cannot do",
                archive.location
            ),
        }
    }

    Ok(())
}

async fn store_artifacts(
    ctx: &AppContext,
    label: &str,
    package: &ResolvedPackage,
    workspace: &Path,
) -> Result<Vec<ObjectFile>> {
    let mut files = Vec::new();

    for artifact in &package.recipe.artifacts {
        let source = workspace.join(&artifact.from);
        let Some(metadata) = metadata_if_exists(&source).await? else {
            bail!("`{label}` left no `{}` behind", artifact.from);
        };

        if metadata.is_dir() {
            bail!(
                "`{label}` selects the folder `{}`, but what a `build` leaves is selected file by file",
                artifact.from
            );
        }

        files.push(ObjectFile {
            path: artifact.destination(),
            object: ctx.store.objects().put(&source).await?,
            executable: is_executable(&metadata),
        });
    }

    Ok(files)
}
