use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::location::Location;
use mcman_kdl::Spanned;
use mcman_model::{
    manifest::{EntryKind, PackageDeclaration, PackageInput},
    package::{
        source::{download::Download, PackageSource},
        BuiltPackage, Package, PackageContents,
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
    declaration: &Spanned<PackageDeclaration>,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Package, ResolveError> {
    let sources: Vec<Vec<PackageSource>> = stream::iter(&declaration.inputs)
        .then(|input| async move {
            resolve_input(ctx, manifest, &input.value, platforms, parent)
                .await
                .map_err(|source| {
                    ResolveError::provider(&EntryKind::Use.label(&input.value), input.span, source)
                })
        })
        .try_collect()
        .await?;

    Ok(PackageContents::Built(BuiltPackage {
        sources: sources.concat(),
        recipe: declaration.recipe.clone(),
    })
    .into())
}

async fn resolve_input(
    ctx: &AppContext,
    manifest: &Location,
    input: &PackageInput,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Vec<PackageSource>, ProviderError> {
    let addon = match input {
        PackageInput::Git(request) => return Ok(vec![PackageSource::Git(pin_git(request).await?)]),
        PackageInput::Addon(addon) => addon,
    };

    let downloads: Vec<Vec<Download>> = resolve_addon(ctx, manifest, addon, platforms, parent)
        .await?
        .packages
        .into_iter()
        .map(|package| match package.contents {
            PackageContents::Downloads(downloads) => Ok(downloads),
            PackageContents::Built(_) | PackageContents::Extracted(_) => {
                Err(ProviderError::NestedBuild)
            }
            PackageContents::Local(_) => Err(ProviderError::LocalFileInPackage),
        })
        .collect::<Result<_, _>>()?;

    Ok(downloads
        .into_iter()
        .flatten()
        .map(PackageSource::Download)
        .collect())
}
