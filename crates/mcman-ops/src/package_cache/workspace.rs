use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{files_under, is_executable, metadata_if_exists},
    relative_path::RelativePath,
};
use mcman_model::package::{
    artifact::PackageArtifact, source::BuildInput, ResolvedPackageHash, WorkspaceBuild,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, Diagnostic, Result};
use thiserror::Error;

use crate::{
    context::AppContext,
    package_cache::{
        build::{fetch_git, run_build, BuildLog, ExecuteError},
        download::download_object,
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
    label: &str,
    id: &ResolvedPackageHash,
    package: &WorkspaceBuild,
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let workspace = ctx.store.tmp()?;
    let mut log = BuildLog::new(ctx.store.packages().log_path(&id.0));
    fetch_inputs(ctx, label, package, workspace.path(), &mut log, &task).await?;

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
    label: &str,
    package: &WorkspaceBuild,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<()> {
    for input in &package.inputs {
        match input {
            BuildInput::Download(download) => {
                let object = download_object(ctx, download, parent).await?;
                ctx.store
                    .objects()
                    .copy(&object.key, &workspace.join(&download.path))
                    .await?;
            }
            BuildInput::Git(git) => {
                fetch_git(git, workspace, log, parent)
                    .await
                    .map_err(|source| BuildError::of(label, source))?;
            }
        }
    }

    Ok(())
}

async fn store_artifacts(
    ctx: &AppContext,
    label: &str,
    package: &WorkspaceBuild,
    workspace: &Path,
) -> Result<Vec<ObjectFile>> {
    let mut files = Vec::new();
    let every_file;
    let artifacts = if package.recipe.artifacts.is_empty() {
        every_file = every_file_as_artifact(workspace).await?;
        &every_file
    } else {
        &package.recipe.artifacts
    };

    for artifact in artifacts {
        let source = workspace.join(&artifact.from);
        let Some(metadata) = metadata_if_exists(&source).await? else {
            bail!("`{label}` left no `{}` behind", artifact.from);
        };

        files.push(ObjectFile {
            path: artifact.destination(),
            object: ctx.store.objects().put(&source).await?,
            executable: is_executable(&metadata),
        });
    }

    Ok(files)
}

async fn every_file_as_artifact(workspace: &Path) -> Result<Vec<PackageArtifact>> {
    let mut artifacts = Vec::new();

    for path in files_under(workspace).await? {
        let inside: PathBuf = path
            .strip_prefix(workspace)
            .expect("files_under only lists paths under the folder")
            .to_owned();

        if inside.components().any(|part| part.as_os_str() == ".git") {
            continue;
        }

        let from = RelativePath::parse(&inside.to_string_lossy())?;
        artifacts.push(PackageArtifact {
            to: Some(from.clone()),
            from,
        });
    }

    Ok(artifacts)
}
