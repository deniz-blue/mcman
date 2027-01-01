use async_trait::async_trait;
use mcman_api::neoforge::NeoForgeClient;
use mcman_model::{
    addons::{neoforge::NeoForgeAddon, AddonSource},
    lockfile::Entry,
    platform::{Platform, PlatformKind},
};

use crate::{
    addon::{
        exact,
        installer::{installed_by, installer_build},
        written_platform, AddonBuild, ResolveAddon, ResolveContext, ResolvedAddon,
    },
    error::ProviderError,
    platform::latest::latest_neoforge,
};

#[async_trait]
impl ResolveAddon for NeoForgeAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let app = context.app;
        let minecraft = context.minecraft_version()?;
        let declared = exact(&self.version).or(context.platform_version(PlatformKind::NeoForge));
        let version = match declared {
            Some(version) => version.to_owned(),
            None => latest_neoforge(app, minecraft).await?,
        };

        let maven =
            NeoForgeClient::with_base_url(app.cached_http.clone(), &app.api_urls.neoforge_maven);
        let installer = maven.published_installer(minecraft, &version).await?;
        let installer = installer.ok_or_else(|| ProviderError::NoInstaller {
            loader: format!("NeoForge {version} for Minecraft {minecraft}"),
        })?;
        let (installer, _) = context.pin_installer(installer).await?;
        let resolved = AddonSource::NeoForge(Self {
            install: self.install,
            version: Some(version),
        });

        installed_by(resolved, &installer, self.install)
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let mut asked_about: Vec<Platform> = written_platform(platforms, PlatformKind::Minecraft)
            .into_iter()
            .collect();
        if exact(&self.version).is_none() {
            asked_about.extend(written_platform(platforms, PlatformKind::NeoForge));
        }

        asked_about
    }

    fn needed_build(&self, entry: &Entry) -> Result<Option<AddonBuild>, ProviderError> {
        installer_build(entry, self.install)
    }
}
