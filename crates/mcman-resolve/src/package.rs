use futures::{stream, StreamExt, TryStreamExt};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::AddonSource,
    lockfile::{Locked, LockedPackage},
    manifest::{EntryNodeKind, Package},
    package::{folder::PinnedFolder, recipe::BuildRecipe, source::PinnedInput, ResolvedPackage},
};

use crate::{
    addon::{ResolveAddon, ResolveContext},
    artifacts::artifacts_of_selections,
    context::AppContext,
    error::{ProviderError, ResolveError},
    git::pin_git,
};

impl ResolveContext<'_> {
    pub async fn resolve_package(
        &self,
        declaration: &Spanned<Package>,
    ) -> Result<ResolvedPackage, ResolveError> {
        let inputs = self.resolve_inputs(&declaration.inputs).await?;

        Ok(ResolvedPackage {
            recipe: recipe_of(self.app, declaration, &inputs).await?,
            inputs,
            ..ResolvedPackage::default()
        })
    }

    pub async fn reread_package(
        &self,
        declaration: &Spanned<Package>,
        held: &LockedPackage,
        recipe_may_change: bool,
    ) -> Result<LockedPackage, ResolveError> {
        let mut packages = Vec::with_capacity(held.packages.len());

        for package in &held.packages {
            let inputs = declaration.inputs.iter();
            let local = inputs.filter(|input| !input.value.is_pinned_by_lockfile());
            let read = self.resolve_inputs(local).await?;
            let inputs = with_folder_files(&package.inputs, read);
            let recipe = if inputs != package.inputs && recipe_may_change {
                recipe_of(self.app, declaration, &inputs).await?
            } else {
                package.recipe.clone()
            };
            packages.push(ResolvedPackage {
                inputs,
                recipe,
                meta: package.meta.clone(),
                source: package.source.clone(),
            });
        }

        Ok(Locked {
            line: held.line.clone(),
            resolved: held.resolved.clone(),
            directory: held.directory.clone(),
            packages,
        })
    }

    async fn resolve_inputs<'d>(
        &self,
        declared: impl IntoIterator<Item = &'d Spanned<AddonSource>>,
    ) -> Result<Vec<PinnedInput>, ResolveError> {
        let resolved: Vec<Vec<PinnedInput>> = stream::iter(declared)
            .then(|input| async move {
                self.resolve_input(&input.value).await.map_err(|source| {
                    let label = EntryNodeKind::Use.label(&input.value);

                    ResolveError::provider(&label, input.span, source)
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

    async fn resolve_input(&self, input: &AddonSource) -> Result<Vec<PinnedInput>, ProviderError> {
        if let AddonSource::Git(request) = input {
            return Ok(vec![PinnedInput::Git(pin_git(request).await?)]);
        }

        let packages = input.resolve(self).await?.packages;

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
}

pub async fn recipe_of(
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
            &EntryNodeKind::Package.label(&declaration.name),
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
