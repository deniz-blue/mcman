use async_trait::async_trait;
use mcman_api::hangar::{HangarClient, HangarPlatform, HangarVersion};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, hangar::HangarAddon, AddonSource},
    package::ResolvedPackage,
    platform::{Platform, PlatformKind},
    version::LATEST,
};

use crate::{
    addon::{exact, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for HangarAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let lookup = HangarLookup {
            context,
            addon: self,
            client: context.app.hangar(),
            platform: hangar_platform_of(context.platforms)
                .ok_or(ProviderError::PlatformRequired)?
                .1,
        };

        let version = lookup.version().await?;
        let request = lookup.download_of(&version)?;
        let download = context.pin_download(&request).await?;
        let resolved = AddonSource::Hangar(Self {
            project: self.project.clone(),
            version: Some(version.name),
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let Some((kind, hangar)) = hangar_platform_of(platforms) else {
            return Vec::new();
        };
        let mut asked_about = vec![Platform::unpinned(kind)];
        if exact(&self.version).is_none() && hangar == HangarPlatform::Paper {
            asked_about.extend(written_platform(platforms, PlatformKind::Minecraft));
        }

        asked_about
    }
}

fn hangar_platform_of(platforms: &[Platform]) -> Option<(PlatformKind, HangarPlatform)> {
    platforms.iter().find_map(|platform| {
        let hangar = match platform.kind {
            PlatformKind::Velocity => HangarPlatform::Velocity,
            PlatformKind::BungeeCord => HangarPlatform::Waterfall,
            PlatformKind::Paper
            | PlatformKind::Purpur
            | PlatformKind::Folia
            | PlatformKind::Spigot
            | PlatformKind::Bukkit => HangarPlatform::Paper,
            PlatformKind::Minecraft
            | PlatformKind::Sponge
            | PlatformKind::Fabric
            | PlatformKind::Quilt
            | PlatformKind::NeoForge
            | PlatformKind::Forge => return None,
        };

        Some((platform.kind, hangar))
    })
}

struct HangarLookup<'a> {
    context: &'a ResolveContext<'a>,
    addon: &'a HangarAddon,
    client: HangarClient,
    platform: HangarPlatform,
}

impl HangarLookup<'_> {
    async fn version(&self) -> Result<HangarVersion, ProviderError> {
        match exact(&self.addon.version) {
            Some(number) => self.numbered_version(number).await,
            None => self.latest_release().await,
        }
    }

    async fn numbered_version(&self, number: &str) -> Result<HangarVersion, ProviderError> {
        let project = &self.addon.project;
        let found = self.client.version(project, number).await?;

        found.ok_or_else(|| ProviderError::NotFound {
            kind: "Hangar version",
            name: format!("{project} {number}"),
        })
    }

    async fn latest_release(&self) -> Result<HangarVersion, ProviderError> {
        let project = &self.addon.project;
        let minecraft = Platform::minecraft_version(self.context.platforms)
            .filter(|_| self.platform == HangarPlatform::Paper);
        let releases = self
            .client
            .latest_release(project, self.platform, minecraft)
            .await?;
        let releases = releases.ok_or_else(|| ProviderError::NotFound {
            kind: "Hangar project",
            name: project.clone(),
        })?;

        releases
            .result
            .into_iter()
            .next()
            .ok_or_else(|| ProviderError::NoMatchingVersion {
                requested: LATEST.to_owned(),
            })
    }

    fn download_of(&self, version: &HangarVersion) -> Result<DownloadAddon, ProviderError> {
        let name = format!("{} {}", self.addon.project, version.name);
        let download = version.downloads.get(&self.platform).ok_or_else(|| {
            ProviderError::NoPlatformDownload {
                name: name.clone(),
                platform: self.platform.name(),
            }
        })?;
        let (Some(url), Some(file)) = (&download.download_url, &download.file_info) else {
            return Err(ProviderError::HostedElsewhere {
                name,
                url: download.external_url.clone().unwrap_or_default(),
            });
        };

        Ok(DownloadAddon {
            url: url.clone(),
            path: RelativePath::parse(&file.name)?,
            checksums: Some(Checksums::new(
                ChecksumAlgorithm::Sha256,
                file.sha256_hash.clone(),
            )?),
            size: Some(file.size_bytes),
        })
    }
}
