use mcman_api::{
    fabric::FabricMetaClient,
    forge::ForgeClient,
    mojang::{MojangClient, MojangVersionType},
    neoforge::{neoforge_version_prefix, NeoForgeClient},
    papermc::PaperMcClient,
    quilt::QuiltMetaClient,
};
use mcman_model::platform::PlatformKind;
use miette::{IntoDiagnostic, Result};

use crate::context::AppContext;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformVersion {
    pub version: String,
    pub note: &'static str,
}

fn plain(version: String) -> PlatformVersion {
    PlatformVersion { version, note: "" }
}

fn marked_stable(version: String, is_stable: bool) -> PlatformVersion {
    let note = if is_stable { "stable" } else { "" };

    PlatformVersion { version, note }
}

pub async fn platform_versions(
    ctx: &AppContext,
    platform: PlatformKind,
    minecraft: Option<&str>,
) -> Result<Vec<PlatformVersion>> {
    let http = ctx.cached_http.clone();

    Ok(match platform {
        PlatformKind::Minecraft => {
            let manifest = MojangClient::new(http)
                .version_manifest()
                .await
                .into_diagnostic()?;

            manifest
                .versions
                .into_iter()
                .filter(|version| version.kind == MojangVersionType::Release)
                .map(|version| plain(version.id))
                .collect()
        }
        PlatformKind::Fabric => FabricMetaClient::new(http)
            .loader_versions()
            .await
            .into_diagnostic()?
            .into_iter()
            .map(|loader| marked_stable(loader.version, loader.stable))
            .collect(),
        PlatformKind::Quilt => QuiltMetaClient::new(http)
            .loader_versions()
            .await
            .into_diagnostic()?
            .into_iter()
            .map(|loader| {
                let is_stable = loader.is_stable();
                marked_stable(loader.version, is_stable)
            })
            .collect(),
        PlatformKind::NeoForge => neoforge(
            NeoForgeClient::new(http)
                .versions()
                .await
                .into_diagnostic()?,
            minecraft,
        ),
        PlatformKind::Forge => {
            let promotions = ForgeClient::new(http)
                .promotions()
                .await
                .into_diagnostic()?;

            minecraft
                .and_then(|minecraft| promotions.latest_for(minecraft))
                .map(|latest| plain(latest.to_owned()))
                .into_iter()
                .collect()
        }
        PlatformKind::Velocity => PaperMcClient::new(http)
            .versions("velocity")
            .await
            .into_diagnostic()?
            .unwrap_or_default()
            .into_iter()
            .map(|version| plain(version.version.id))
            .collect(),
        _ => Vec::new(),
    })
}

fn neoforge(versions: Vec<String>, minecraft: Option<&str>) -> Vec<PlatformVersion> {
    let prefix = minecraft.map(neoforge_version_prefix).unwrap_or_default();
    let numbers = |version: &str| -> Vec<u64> {
        version
            .split(['.', '-'])
            .map_while(|part| part.parse().ok())
            .collect()
    };
    let mut found: Vec<String> = versions
        .into_iter()
        .filter(|version| version.starts_with(&prefix))
        .collect();
    found.sort_by_cached_key(|version| std::cmp::Reverse(numbers(version)));

    found
        .into_iter()
        .map(|version| PlatformVersion {
            note: if version.contains('-') { "beta" } else { "" },
            version,
        })
        .collect()
}
