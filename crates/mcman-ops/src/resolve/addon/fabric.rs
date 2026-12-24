use mcman_api::fabric::FabricMetaClient;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, fabric::FabricLoaderAddon},
    package::ResolvedPackage,
    platform::{minecraft::MinecraftPlatform, Platform},
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{addon::exact, FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &FabricLoaderAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<FabricLoaderAddon>, ProviderError> {
    let minecraft =
        MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?;
    let client =
        FabricMetaClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.fabric_meta);
    let loader = match exact(&addon.loader).or_else(|| platform_loader(platforms)) {
        Some(loader) => loader.to_owned(),
        None => latest_stable_loader(&client).await?,
    };
    let installer = match exact(&addon.installer) {
        Some(installer) => installer.to_owned(),
        None => latest_stable_installer(&client).await?,
    };

    let request = DownloadAddon {
        url: client.server_launcher_url(minecraft, &loader, &installer),
        path: RelativePath::parse(&format!(
            "fabric-server-mc.{minecraft}-loader.{loader}-launcher.{installer}.jar"
        ))?,
        checksums: None,
        size: None,
    };
    let download = this_run.pin_download(ctx, &request, parent).await?;
    let resolved = FabricLoaderAddon {
        loader: Some(loader),
        installer: Some(installer),
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

fn platform_loader(platforms: &[Platform]) -> Option<&str> {
    platforms.iter().find_map(|platform| match platform {
        Platform::Fabric(fabric) => exact(&fabric.loader),
        _ => None,
    })
}

async fn latest_stable_loader(client: &FabricMetaClient) -> Result<String, ProviderError> {
    client
        .loader_versions()
        .await?
        .into_iter()
        .find(|loader| loader.stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_version)
}

async fn latest_stable_installer(client: &FabricMetaClient) -> Result<String, ProviderError> {
    client
        .installer_versions()
        .await?
        .into_iter()
        .find(|installer| installer.stable)
        .map(|installer| installer.version)
        .ok_or_else(no_stable_version)
}

fn no_stable_version() -> ProviderError {
    ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    }
}
