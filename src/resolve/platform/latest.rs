use reqwest_middleware::ClientWithMiddleware;

use crate::{
    api::{
        fabric::{FabricLoaderVersion, FabricMetaClient},
        forge::{ForgeClient, ForgePromotions},
        mojang::{MojangClient, MojangVersionManifest},
        neoforge::{neoforge_version_prefix, NeoForgeClient},
        quilt::{QuiltLoaderVersion, QuiltMetaClient},
    },
    resolve::{ProviderError, LATEST},
};

pub async fn latest_minecraft_release(
    http: &ClientWithMiddleware,
) -> Result<String, ProviderError> {
    let manifest: MojangVersionManifest =
        MojangClient::new(http.clone()).version_manifest().await?;

    Ok(manifest.latest.release)
}

pub async fn latest_fabric_loader(http: &ClientWithMiddleware) -> Result<String, ProviderError> {
    FabricMetaClient::new(http.clone())
        .loader_versions::<Vec<FabricLoaderVersion>>()
        .await?
        .into_iter()
        .find(|loader| loader.stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_loader)
}

pub async fn latest_quilt_loader(http: &ClientWithMiddleware) -> Result<String, ProviderError> {
    QuiltMetaClient::new(http.clone())
        .loader_versions::<Vec<QuiltLoaderVersion>>()
        .await?
        .into_iter()
        .find(QuiltLoaderVersion::is_stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_loader)
}

pub async fn latest_neoforge(
    http: &ClientWithMiddleware,
    minecraft: &str,
) -> Result<String, ProviderError> {
    let prefix = neoforge_version_prefix(minecraft);

    NeoForgeClient::new(http.clone())
        .versions()
        .await?
        .into_iter()
        .filter_map(|version| {
            let build: u64 = version.strip_prefix(&prefix)?.parse().ok()?;
            Some((build, version))
        })
        .max_by_key(|(build, _)| *build)
        .map(|(_, version)| version)
        .ok_or_else(|| no_stable_release(minecraft))
}

pub async fn latest_forge(
    http: &ClientWithMiddleware,
    minecraft: &str,
) -> Result<String, ProviderError> {
    ForgeClient::new(http.clone())
        .promotions::<ForgePromotions>()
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
