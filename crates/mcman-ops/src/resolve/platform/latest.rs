use mcman_api::{
    fabric::FabricMetaClient,
    forge::ForgeClient,
    mojang::MojangClient,
    neoforge::NeoForgeClient,
    quilt::{QuiltLoaderVersion, QuiltMetaClient},
};
use mcman_model::satisfies::LATEST;
use reqwest_middleware::ClientWithMiddleware;

use crate::{context::AppContext, resolve::error::ProviderError};

pub async fn latest_minecraft_release(
    http: &ClientWithMiddleware,
) -> Result<String, ProviderError> {
    let manifest = MojangClient::new(http.clone()).version_manifest().await?;

    Ok(manifest.latest.release)
}

pub async fn latest_fabric_loader(http: &ClientWithMiddleware) -> Result<String, ProviderError> {
    FabricMetaClient::new(http.clone())
        .loader_versions()
        .await?
        .into_iter()
        .find(|loader| loader.stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_loader)
}

pub async fn latest_quilt_loader(http: &ClientWithMiddleware) -> Result<String, ProviderError> {
    QuiltMetaClient::new(http.clone())
        .loader_versions()
        .await?
        .into_iter()
        .find(QuiltLoaderVersion::is_stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_loader)
}

pub async fn latest_neoforge(ctx: &AppContext, minecraft: &str) -> Result<String, ProviderError> {
    NeoForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.neoforge_maven)
        .versions_for(minecraft)
        .await?
        .into_iter()
        .filter_map(|version| {
            let numbers: Vec<u64> = version
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            Some((numbers, version))
        })
        .max()
        .map(|(_, version)| version)
        .ok_or_else(|| no_stable_release(minecraft))
}

pub async fn latest_forge(ctx: &AppContext, minecraft: &str) -> Result<String, ProviderError> {
    ForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.forge_files)
        .promotions()
        .await?
        .latest_for(minecraft)
        .map(str::to_owned)
        .ok_or_else(|| no_stable_release(minecraft))
}

fn no_stable_loader() -> ProviderError {
    ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    }
}

fn no_stable_release(minecraft: &str) -> ProviderError {
    ProviderError::NoStableRelease {
        minecraft: minecraft.to_owned(),
    }
}
