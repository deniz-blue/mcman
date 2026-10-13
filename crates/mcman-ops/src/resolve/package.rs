use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::location::Location;
use mcman_kdl::Spanned;
use mcman_model::{
    addons::AddonSource,
    manifest::{EntryKind, Package},
    package::{
        source::{download::Download, BuildInput},
        FileSource, ResolvedPackage, WorkspaceBuild,
    },
    platform::Platform,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{addon::resolve_addon, git::pin_git, ProviderError, ResolveError},
};

pub async fn resolve_package(
    ctx: &AppContext,
    manifest: &Location,
    declaration: &Spanned<Package>,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ResolveError> {
    let inputs: Vec<Vec<BuildInput>> = stream::iter(&declaration.inputs)
        .then(|input| async move {
            resolve_input(ctx, manifest, &input.value, platforms, parent)
                .await
                .map_err(|source| {
                    ResolveError::provider(&EntryKind::Use.label(&input.value), input.span, source)
                })
        })
        .try_collect()
        .await?;

    Ok(FileSource::Build(WorkspaceBuild {
        inputs: inputs.concat(),
        recipe: declaration.recipe.clone(),
    })
    .into())
}

async fn resolve_input(
    ctx: &AppContext,
    manifest: &Location,
    input: &AddonSource,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Vec<BuildInput>, ProviderError> {
    if let AddonSource::Git(request) = input {
        return Ok(vec![BuildInput::Git(pin_git(request).await?)]);
    }

    let downloads: Vec<Vec<Download>> = resolve_addon(ctx, manifest, input, platforms, parent)
        .await?
        .packages
        .into_iter()
        .map(|package| match package.source {
            FileSource::Downloads(downloads) => Ok(downloads),
            FileSource::Build(_) | FileSource::ArchiveEntries(_) => Err(ProviderError::NestedBuild),
            FileSource::LocalFiles(_) => Err(ProviderError::LocalFileInPackage),
        })
        .collect::<Result<_, _>>()?;

    Ok(downloads
        .into_iter()
        .flatten()
        .map(BuildInput::Download)
        .collect())
}
