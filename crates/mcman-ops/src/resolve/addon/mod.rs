use mcman_model::{addons::Addon, platform::Platform};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{ProviderError, Resolved},
};

use download::Downloads;
use jenkins::Jenkins;
use modrinth::Modrinth;
use spigot::Spigot;

pub mod download;
pub mod jenkins;
pub mod modrinth;
pub mod spigot;

pub trait AddonResolver {
    type Addon: Into<Addon>;

    async fn resolve(
        &self,
        addon: &Self::Addon,
        platforms: &[Platform],
        parent: &TaskHandle,
    ) -> Result<Resolved<Self::Addon>, ProviderError>;
}

pub async fn resolve_addon(
    ctx: &AppContext,
    addon: &Addon,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Resolved<Addon>, ProviderError> {
    match addon {
        Addon::Modrinth(inner) => resolve_with(Modrinth::new(ctx), inner, platforms, parent).await,
        Addon::Download(inner) => resolve_with(Downloads::new(ctx), inner, platforms, parent).await,
        Addon::Jenkins(inner) => resolve_with(Jenkins::new(ctx), inner, platforms, parent).await,
        Addon::Spigot(inner) => resolve_with(Spigot::new(ctx), inner, platforms, parent).await,
        Addon::PaperMc(_)
        | Addon::FabricLoader(_)
        | Addon::Hangar(_)
        | Addon::CurseForge(_)
        | Addon::GitHub(_)
        | Addon::Maven(_) => Err(ProviderError::Unsupported {
            type_name: addon.type_name(),
        }),
    }
}

async fn resolve_with<R: AddonResolver>(
    resolver: R,
    addon: &R::Addon,
    platforms: &[Platform],
    parent: &TaskHandle,
) -> Result<Resolved<Addon>, ProviderError> {
    let resolved = resolver.resolve(addon, platforms, parent).await?;

    Ok(resolved.map(Into::into))
}
