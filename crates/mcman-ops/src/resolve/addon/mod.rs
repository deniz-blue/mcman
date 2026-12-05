use mcman_io::location::Location;
use mcman_model::{
    addons::AddonSource,
    package::{recipe::BuildRecipe, source::PinnedInput, ResolvedPackage},
    platform::Platform,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        artifacts::artifacts_of_selections, git::pin_git, CopiedLocations, ProviderError, Resolved,
    },
};

use download::Downloads;
use jenkins::Jenkins;
use modrinth::Modrinth;
use spigot::Spigot;

pub mod download;
pub mod jenkins;
pub mod local;
pub mod modrinth;
pub mod spigot;

pub trait AddonResolver {
    type Addon: Into<AddonSource>;

    async fn resolve(
        &self,
        addon: &Self::Addon,
        platforms: &[Platform],
        parent: &TaskHandle,
    ) -> Result<Resolved<Self::Addon>, ProviderError>;
}

pub async fn resolve_addon(
    ctx: &AppContext,
    manifest: &Location,
    addon: &AddonSource,
    platforms: &[Platform],
    copied: &CopiedLocations,
    parent: &TaskHandle,
) -> Result<Resolved<AddonSource>, ProviderError> {
    match addon {
        AddonSource::Modrinth(inner) => {
            resolve_with(Modrinth::new(ctx), inner, platforms, parent).await
        }
        AddonSource::Download(inner) => {
            resolve_with(Downloads::new(ctx), inner, platforms, parent).await
        }
        AddonSource::Jenkins(inner) => {
            resolve_with(Jenkins::new(ctx), inner, platforms, parent).await
        }
        AddonSource::Spigot(inner) => {
            resolve_with(Spigot::new(ctx), inner, platforms, parent).await
        }
        AddonSource::File(inner) => Ok(local::resolve_file(ctx, manifest, inner, copied)
            .await?
            .map(Into::into)),
        AddonSource::Folder(inner) => Ok(local::resolve_folder(ctx, manifest, inner, copied)
            .await?
            .map(Into::into)),
        AddonSource::Git(inner) => {
            let inputs = vec![PinnedInput::Git(pin_git(inner).await?)];
            let artifacts = artifacts_of_selections(ctx, &inputs, false, &[]).await?;
            let checkout = ResolvedPackage {
                inputs,
                recipe: BuildRecipe {
                    build: None,
                    artifacts,
                },
                ..ResolvedPackage::default()
            };

            Ok(Resolved::new(addon.clone(), checkout))
        }
        AddonSource::PaperMc(_)
        | AddonSource::FabricLoader(_)
        | AddonSource::Hangar(_)
        | AddonSource::CurseForge(_)
        | AddonSource::GitHub(_)
        | AddonSource::Maven(_) => Err(ProviderError::Unsupported {
            type_name: addon.type_name(),
        }),
    }
}

async fn resolve_with<R: AddonResolver>(
    resolver: R,
    addon: &R::Addon,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Resolved<AddonSource>, ProviderError> {
    let resolved = resolver.resolve(addon, platforms, parent).await?;

    Ok(resolved.map(Into::into))
}
