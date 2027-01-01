use std::path::Path;

use mcman_io::{
    fs::{files_under, is_executable, make_executable, metadata_if_exists, write_atomically},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    lockfile::PackageEntry,
    package::{source::PinnedInput, ResolvedPackage},
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;

use crate::{
    context::AppContext,
    package_cache::{
        build::{execute::ExecuteError, git::fetch_git, log::BuildLog, run_build},
        download::{download_object, find_or_copy_into_store},
        object_file::ObjectFile,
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

struct Workspace<'a> {
    folder: &'a Path,
    log: BuildLog,
}

pub async fn build_in_workspace(
    ctx: &AppContext,
    manifest: &Location,
    entry: &PackageEntry<'_>,
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let folder = ctx.store.tmp()?;
    let mut workspace = Workspace {
        folder: folder.path(),
        log: BuildLog::new(ctx.store.packages().log_path(&entry.id.0)),
    };
    workspace.fetch_inputs(ctx, manifest, entry, &task).await?;

    if let Some(build) = &entry.package.recipe.build {
        run_build(build, workspace.folder, &mut workspace.log, &task)
            .await
            .map_err(|source| BuildError::of(&entry.label, source))?;
    }

    let files = store_artifacts(ctx, &entry.label, entry.package, workspace.folder).await?;
    let size: u64 = files.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Built, Some(Amount::Bytes(size)));

    Ok(files)
}

impl Workspace<'_> {
    async fn fetch_inputs(
        &mut self,
        ctx: &AppContext,
        manifest: &Location,
        entry: &PackageEntry<'_>,
        parent: &TaskHandle,
    ) -> Result<()> {
        let label = &entry.label;
        for input in &entry.package.inputs {
            match input {
                PinnedInput::Download(download) => {
                    let object = download_object(ctx, download, parent).await?;
                    ctx.store
                        .objects()
                        .copy(&object.key, &self.folder.join(&download.path))
                        .await?;
                }
                PinnedInput::Git(git) => {
                    fetch_git(git, self.folder, &mut self.log, parent)
                        .await
                        .map_err(|source| BuildError::of(label, source))?;
                }
                PinnedInput::Folder(folder) => {
                    for file in &folder.files {
                        let source = manifest.join(&folder.location_of(file))?;
                        let object =
                            find_or_copy_into_store(ctx, &source, Some(&file.checksums)).await?;
                        let destination = self.folder.join(&file.destination);
                        ctx.store.objects().copy(&object.key, &destination).await?;

                        if file.executable {
                            make_executable(&destination).await?;
                        }
                    }
                }
                PinnedInput::Text(text) => {
                    write_atomically(&self.folder.join(&text.path), text.contents.as_bytes())
                        .await?;
                }
                PinnedInput::Profile(profile) => {
                    let text = ctx.fabric_profile_text(profile).await?;
                    write_atomically(&self.folder.join(&profile.path), text.as_bytes()).await?;
                }
                PinnedInput::Archive(archive) => {
                    bail!(
                "`{label}` takes the archive {}, which a package with a `build` or a `git` cannot do",
                archive.location
            );
                }
            }
        }

        Ok(())
    }
}

async fn store_artifacts(
    ctx: &AppContext,
    label: &str,
    package: &ResolvedPackage,
    workspace: &Path,
) -> Result<Vec<ObjectFile>> {
    let mut files = Vec::new();
    let input_logs: Vec<String> = package
        .inputs
        .iter()
        .filter_map(|input| match input {
            PinnedInput::Download(download) => Some(format!("{}.log", download.path.file_name()?)),
            _ => None,
        })
        .collect();
    let input_logs: Vec<&str> = input_logs.iter().map(String::as_str).collect();

    for artifact in &package.recipe.artifacts {
        let source = workspace.join(&artifact.from);
        let Some(metadata) = metadata_if_exists(&source).await? else {
            bail!("`{label}` left no `{}` behind", artifact.from);
        };

        if !metadata.is_dir() {
            files.push(built_file(ctx, artifact.destination(), &source).await?);
            continue;
        }

        for file in files_under(&source, &input_logs)? {
            let inside = file.strip_prefix(&source).into_diagnostic()?;
            let inside = RelativePath::parse(&inside.to_string_lossy()).into_diagnostic()?;
            files.push(built_file(ctx, artifact.destination().join(&inside), &file).await?);
        }
    }

    Ok(files)
}

async fn built_file(ctx: &AppContext, path: RelativePath, source: &Path) -> Result<ObjectFile> {
    let metadata = tokio::fs::metadata(source).await.into_diagnostic()?;

    Ok(ObjectFile {
        path,
        object: ctx.store.objects().put(source).await?,
        executable: is_executable(&metadata),
    })
}
