use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::location::Location;
use mcman_kdl::Spanned;
use mcman_model::{
    addons::AddonSource,
    manifest::{EntryKind, Package},
    package::{recipe::BuildRecipe, source::PinnedInput, ResolvedPackage},
    platform::Platform,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::resolve_addon, artifacts::artifacts_of_selections, git::pin_git, CopiedLocations,
        ProviderError, ResolveError,
    },
};

pub async fn resolve_package(
    ctx: &AppContext,
    manifest: &Location,
    declaration: &Spanned<Package>,
    platforms: &[Platform],
    copied: &CopiedLocations,
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ResolveError> {
    let resolved: Vec<Vec<PinnedInput>> = stream::iter(&declaration.inputs)
        .then(|input| async move {
            resolve_input(ctx, manifest, &input.value, platforms, copied, parent)
                .await
                .map_err(|source| {
                    ResolveError::provider(&EntryKind::Use.label(&input.value), input.span, source)
                })
        })
        .try_collect()
        .await?;

    let mut inputs: Vec<PinnedInput> = Vec::new();
    for input in resolved.into_iter().flatten() {
        add_input(&mut inputs, input);
    }

    let artifacts = artifacts_of_selections(
        ctx,
        &inputs,
        declaration.build.is_some(),
        &declaration.selections,
    )
    .await
    .map_err(|source| {
        ResolveError::provider(
            &EntryKind::Package.label(&declaration.name),
            declaration.span,
            source,
        )
    })?;

    Ok(ResolvedPackage {
        inputs,
        recipe: BuildRecipe {
            build: declaration.build.clone(),
            artifacts,
        },
        ..ResolvedPackage::default()
    })
}

fn add_input(inputs: &mut Vec<PinnedInput>, input: PinnedInput) {
    if let PinnedInput::Folder(added) = &input {
        let same_folder = inputs.iter_mut().find_map(|held| match held {
            PinnedInput::Folder(held) if held.location == added.location => Some(held),
            _ => None,
        });

        if let Some(held) = same_folder {
            held.files.extend(added.files.iter().cloned());
            return;
        }
    }

    inputs.push(input);
}

async fn resolve_input(
    ctx: &AppContext,
    manifest: &Location,
    input: &AddonSource,
    platforms: &[Platform],
    copied: &CopiedLocations,
    parent: &TaskHandle,
) -> Result<Vec<PinnedInput>, ProviderError> {
    if let AddonSource::Git(request) = input {
        return Ok(vec![PinnedInput::Git(pin_git(request).await?)]);
    }

    let packages = resolve_addon(ctx, manifest, input, platforms, copied, parent)
        .await?
        .packages;

    if packages
        .iter()
        .any(|package| package.recipe.build.is_some())
    {
        return Err(ProviderError::NestedBuild);
    }

    Ok(packages
        .into_iter()
        .flat_map(|package| package.inputs)
        .collect())
}
