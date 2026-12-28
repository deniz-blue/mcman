use async_trait::async_trait;
use mcman_api::hangar::{HangarPlatform, HangarVersion};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, hangar::HangarAddon, AddonSource},
    package::ResolvedPackage,
    platform::{Platform, PlatformKind},
    project_kind::ProjectKind,
    satisfies::LATEST,
};

use crate::resolve::{
    addon::{exact, mod_or_plugin_folder, no_build, ResolveAddon, ResolveContext, ResolvedAddon},
    ProviderError, Resolved,
};

#[async_trait]
impl ResolveAddon for HangarAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        if mod_or_plugin_folder(context.folder) == Some(ProjectKind::Mod) {
            let way_out = "Hangar only has plugins, so move it to `plugins/`.";

            return Err(no_build(
                context.folder,
                ProjectKind::Mod,
                &self.project,
                way_out,
            ));
        }

        let platform = hangar_platform(context.platforms).ok_or(ProviderError::PlatformRequired)?;
        let version = wanted_version(context, self, platform).await?;
        let name = format!("{} {}", self.project, version.name);
        let download =
            version
                .downloads
                .get(&platform)
                .ok_or_else(|| ProviderError::NoPlatformDownload {
                    name: name.clone(),
                    platform: platform.name(),
                })?;
        let (Some(url), Some(file)) = (&download.download_url, &download.file_info) else {
            return Err(ProviderError::HostedElsewhere {
                name,
                url: download.external_url.clone().unwrap_or_default(),
            });
        };

        let request = DownloadAddon {
            url: url.clone(),
            path: RelativePath::parse(&file.name)?,
            checksums: Some(Checksums::new(
                ChecksumAlgorithm::Sha256,
                file.sha256_hash.clone(),
            )?),
            size: Some(file.size_bytes),
        };
        let download = context.pin_download(&request).await?;
        let resolved = AddonSource::Hangar(Self {
            project: self.project.clone(),
            version: Some(version.name),
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }
}

fn hangar_platform(platforms: &[Platform]) -> Option<HangarPlatform> {
    platforms.iter().find_map(|platform| match platform.kind {
        PlatformKind::Velocity => Some(HangarPlatform::Velocity),
        PlatformKind::BungeeCord => Some(HangarPlatform::Waterfall),
        PlatformKind::Paper
        | PlatformKind::Purpur
        | PlatformKind::Folia
        | PlatformKind::Spigot
        | PlatformKind::Bukkit => Some(HangarPlatform::Paper),
        _ => None,
    })
}

async fn wanted_version(
    context: &ResolveContext<'_>,
    addon: &HangarAddon,
    platform: HangarPlatform,
) -> Result<HangarVersion, ProviderError> {
    let client = context.ctx.hangar();
    let project = addon.project.as_str();
    if let Some(version) = exact(&addon.version) {
        let found = client.version(project, version).await?;

        return found.ok_or_else(|| ProviderError::NotFound {
            kind: "Hangar version",
            name: format!("{project} {version}"),
        });
    }
    let minecraft = Platform::minecraft_version(context.platforms)
        .filter(|_| platform == HangarPlatform::Paper);
    let releases = client.latest_release(project, platform, minecraft).await?;
    let releases = releases.ok_or_else(|| ProviderError::NotFound {
        kind: "Hangar project",
        name: project.to_owned(),
    })?;

    releases
        .result
        .into_iter()
        .next()
        .ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: LATEST.to_owned(),
        })
}
