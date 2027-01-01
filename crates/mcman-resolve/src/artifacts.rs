use std::collections::HashSet;

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    manifest::PackageSelection,
    package::{artifact::PackageArtifact, source::PinnedInput},
};

use crate::{context::AppContext, error::ProviderError, git::files_in_commit};

pub async fn artifacts_of_selections(
    ctx: &AppContext,
    inputs: &[PinnedInput],
    has_build: bool,
    selections: &[PackageSelection],
) -> Result<Vec<PackageArtifact>, ProviderError> {
    let artifacts = list_artifacts(ctx, inputs, has_build, selections).await?;
    let mut destinations = HashSet::new();

    for artifact in &artifacts {
        let destination = artifact.destination();

        if !destinations.insert(destination.clone()) {
            return Err(ProviderError::SelectedTwice {
                path: destination.to_string(),
            });
        }
    }

    Ok(artifacts)
}

async fn list_artifacts(
    ctx: &AppContext,
    inputs: &[PinnedInput],
    has_build: bool,
    selections: &[PackageSelection],
) -> Result<Vec<PackageArtifact>, ProviderError> {
    if has_build {
        return Ok(selections
            .iter()
            .map(|selection| PackageArtifact {
                from: selection.from.clone(),
                to: selection.to.clone(),
            })
            .collect());
    }

    let has_git = inputs
        .iter()
        .any(|input| matches!(input, PinnedInput::Git(_)));

    if selections.is_empty() && !has_git {
        return Ok(Vec::new());
    }

    let files = input_files(ctx, inputs).await?;

    if selections.is_empty() {
        return Ok(files
            .into_iter()
            .map(|file| PackageArtifact {
                to: Some(file.clone()),
                from: file,
            })
            .collect());
    }

    let mut artifacts = Vec::new();
    for selection in selections {
        let selected = selected_files(&files, selection)?;

        if selected.is_empty() {
            return Err(ProviderError::NothingSelected {
                path: selection.from.to_string(),
            });
        }

        artifacts.extend(selected);
    }

    Ok(artifacts)
}

async fn input_files(
    ctx: &AppContext,
    inputs: &[PinnedInput],
) -> Result<Vec<RelativePath>, ProviderError> {
    let mut files = Vec::new();

    for input in inputs {
        match input {
            PinnedInput::Download(download) => files.push(download.path.clone()),
            PinnedInput::Text(text) => files.push(text.path.clone()),
            PinnedInput::Folder(folder) => {
                files.extend(folder.files.iter().map(|file| file.destination.clone()));
            }
            PinnedInput::Git(git) => {
                let scratch_repository = ctx.store.tmp()?;
                files.extend(files_in_commit(git, scratch_repository.path()).await?);
            }
            PinnedInput::Profile(profile) => files.push(profile.path.clone()),
            PinnedInput::Archive(_) => {}
        }
    }

    Ok(files)
}

fn selected_files(
    files: &[RelativePath],
    selection: &PackageSelection,
) -> Result<Vec<PackageArtifact>, ProviderError> {
    if files.contains(&selection.from) {
        return Ok(vec![PackageArtifact {
            from: selection.from.clone(),
            to: selection.to.clone(),
        }]);
    }

    let destination = selection.destination();

    files
        .iter()
        .filter_map(|file| {
            let inside = file.as_path().strip_prefix(selection.from.as_path()).ok()?;
            Some((file, inside.to_string_lossy().into_owned()))
        })
        .map(|(file, inside)| {
            Ok(PackageArtifact {
                from: file.clone(),
                to: Some(destination.join(&RelativePath::parse(&inside)?)),
            })
        })
        .collect()
}
