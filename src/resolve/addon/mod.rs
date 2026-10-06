use crate::{
    addons::Addon,
    context::AppContext,
    core::kdl::KdlVariant,
    output::TaskHandle,
    platform::Platform,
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
    type Addon: KdlVariant;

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
        Addon::Modrinth(inner) => Modrinth::new(ctx.cached_http.clone())
            .resolve(inner, platforms, parent)
            .await
            .map(|resolved| resolved.map(Addon::Modrinth)),
        Addon::Download(inner) => Downloads::new(ctx)
            .resolve(inner, platforms, parent)
            .await
            .map(|resolved| resolved.map(Addon::Download)),
        Addon::Jenkins(inner) => Jenkins::new(ctx)
            .resolve(inner, platforms, parent)
            .await
            .map(|resolved| resolved.map(Addon::Jenkins)),
        Addon::Spigot(inner) => Spigot::new(ctx)
            .resolve(inner, platforms, parent)
            .await
            .map(|resolved| resolved.map(Addon::Spigot)),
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
