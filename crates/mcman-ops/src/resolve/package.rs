use futures::{stream, StreamExt, TryStreamExt};
use mcman_kdl::Spanned;
use mcman_model::{
    manifest::{EntryKind, PackageDeclaration, PackageInput},
    package::{
        source::{download::Download, PackageSource},
        BuiltPackage, Package,
    },
    platform::Platform,
};
use mcman_output::TaskHandle;

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{addon::resolve_addon, git::pin_git, ProviderError, ResolveError},
};

pub async fn resolve_package(
    ctx: &AppContext,
    declaration: &Spanned<PackageDeclaration>,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Package, ResolveError> {
    let sources: Vec<Vec<PackageSource>> = stream::iter(&declaration.inputs)
        .map(|input| async move {
            resolve_input(ctx, &input.value, platforms, parent)
                .await
                .map_err(|source| {
                    ResolveError::provider(&EntryKind::Use.label(&input.value), input.span, source)
                })
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    Ok(Package::Built(BuiltPackage {
        sources: sources.concat(),
        recipe: declaration.recipe.clone(),
    }))
}

async fn resolve_input(
    ctx: &AppContext,
    input: &PackageInput,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Vec<PackageSource>, ProviderError> {
    let addon = match input {
        PackageInput::Git(request) => return Ok(vec![PackageSource::Git(pin_git(request).await?)]),
        PackageInput::Addon(addon) => addon,
    };

    let downloads: Vec<Vec<Download>> = resolve_addon(ctx, addon, platforms, parent)
        .await?
        .packages
        .into_iter()
        .map(|package| match package {
            Package::Downloads(downloads) => Ok(downloads),
            Package::Built(_) | Package::Extracted(_) => Err(ProviderError::NestedBuild),
        })
        .collect::<Result<_, _>>()?;

    Ok(downloads
        .into_iter()
        .flatten()
        .map(PackageSource::Download)
        .collect())
}
