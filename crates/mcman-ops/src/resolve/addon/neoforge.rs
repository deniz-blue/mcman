use async_trait::async_trait;
use mcman_api::neoforge::NeoForgeClient;
use mcman_model::{
    addons::{neoforge::NeoForgeAddon, AddonSource},
    platform::PlatformKind,
};

use crate::resolve::{
    addon::{
        exact, installer::package_from_installer, ResolveAddon, ResolveContext, ResolvedAddon,
    },
    error::ProviderError,
    platform::latest::latest_neoforge,
    Resolved,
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
        let package = package_from_installer(installer, self.install)?;
        let resolved = AddonSource::NeoForge(Self {
            install: self.install,
            version: Some(version),
        });

        Ok(Resolved::new(resolved, package))
    }
}
