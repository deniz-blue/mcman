use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::AddonSource,
    manifest::{EntryKind, Package},
    package::{folder::PinnedFolder, recipe::BuildRecipe, source::PinnedInput, ResolvedPackage},
    platform::Platform,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::resolve_addon, artifacts::artifacts_of_selections, git::pin_git, FetchedThisRun,
        ProviderError, ResolveError,
    },
};

pub async fn resolve_package(
    ctx: &AppContext,
    manifest: &Location,
    declaration: &Spanned<Package>,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ResolveError> {
    let inputs = resolve_inputs(
        ctx,
        manifest,
        &declaration.inputs,
        platforms,
        folder,
        this_run,
        parent,
    )
    .await?;

    Ok(ResolvedPackage {
        recipe: recipe_of(ctx, declaration, &inputs).await?,
        inputs,
        ..ResolvedPackage::default()
    })
}

pub async fn reread_local_files(
    ctx: &AppContext,
    manifest: &Location,
    declaration: &Spanned<Package>,
    locked: &ResolvedPackage,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ResolveError> {
    let local = declaration
        .inputs
        .iter()
        .filter(|input| !input.value.is_pinned_by_lockfile());
    let root = RelativePath::root();
    let read = resolve_inputs(ctx, manifest, local, platforms, &root, this_run, parent).await?;
    let inputs = with_folder_files(&locked.inputs, read);

    if inputs == locked.inputs {
        return Ok(locked.clone());
    }

    Ok(ResolvedPackage {
        recipe: recipe_of(ctx, declaration, &inputs).await?,
        inputs,
        meta: locked.meta.clone(),
    })
}

async fn resolve_inputs<'d>(
    ctx: &AppContext,
    manifest: &Location,
    declared: impl IntoIterator<Item = &'d Spanned<AddonSource>>,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Vec<PinnedInput>, ResolveError> {
    let resolved: Vec<Vec<PinnedInput>> = stream::iter(declared)
        .then(|input| async move {
            resolve_input(
                ctx,
                manifest,
                &input.value,
                platforms,
                folder,
                this_run,
                parent,
            )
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

    Ok(inputs)
}

async fn recipe_of(
    ctx: &AppContext,
    declaration: &Spanned<Package>,
    inputs: &[PinnedInput],
) -> Result<BuildRecipe, ResolveError> {
    let artifacts = artifacts_of_selections(
        ctx,
        inputs,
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

    Ok(BuildRecipe {
        build: declaration.build.clone(),
        artifacts,
    })
}

fn with_folder_files(locked: &[PinnedInput], read: Vec<PinnedInput>) -> Vec<PinnedInput> {
    let mut folders = read.into_iter().filter_map(|input| match input {
        PinnedInput::Folder(folder) => Some(folder),
        _ => None,
    });

    locked
        .iter()
        .map(|input| match input {
            PinnedInput::Folder(locked) => PinnedInput::Folder(PinnedFolder {
                location: locked.location.clone(),
                files: folders.next().map(|read| read.files).unwrap_or_default(),
            }),
            other => other.clone(),
        })
        .collect()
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
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Vec<PinnedInput>, ProviderError> {
    if let AddonSource::Git(request) = input {
        return Ok(vec![PinnedInput::Git(pin_git(request).await?)]);
    }

    let packages = resolve_addon(ctx, manifest, input, platforms, folder, this_run, parent)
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
