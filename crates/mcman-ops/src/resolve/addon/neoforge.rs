use mcman_api::neoforge::NeoForgeClient;
use mcman_model::{
    addons::neoforge::NeoForgeServerAddon,
    platform::{minecraft::MinecraftPlatform, Platform},
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::{exact, installed_server::package_from_installer},
        platform::latest_neoforge,
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &NeoForgeServerAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<NeoForgeServerAddon>, ProviderError> {
    let minecraft =
        MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?;
    let version = match exact(&addon.version).or_else(|| platform_loader(platforms)) {
        Some(version) => version.to_owned(),
        None => latest_neoforge(ctx, minecraft).await?,
    };

    let installer =
        NeoForgeClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.neoforge_maven)
            .published_installer(minecraft, &version)
            .await?
            .ok_or_else(|| ProviderError::NoInstaller {
                server: format!("NeoForge {version} for Minecraft {minecraft}"),
            })?;
    let package = package_from_installer(ctx, installer, this_run, parent).await?;
    let resolved = NeoForgeServerAddon {
        version: Some(version),
    };

    Ok(Resolved::new(resolved, package))
}

fn platform_loader(platforms: &[Platform]) -> Option<&str> {
    platforms.iter().find_map(|platform| match platform {
        Platform::NeoForge(neoforge) => exact(&neoforge.loader),
        _ => None,
    })
}
