use std::io::Read;

use async_trait::async_trait;
use mcman_api::forge::ForgeMavenClient;
use mcman_model::{
    addons::{download::DownloadAddon, forge::ForgeAddon, install::InstallKind, AddonSource},
    lockfile::Entry,
    package::ResolvedPackage,
    platform::{Platform, PlatformKind},
};
use mcman_store::StoredObject;
use zip::{result::ZipError, ZipArchive};

use crate::{
    addon::{
        exact, installer::package_from_installer, written_platform, ResolveAddon, ResolveContext,
        ResolvedAddon,
    },
    context::AppContext,
    error::ProviderError,
    platform::latest::latest_forge,
    Resolved,
};

const INSTALLER_COMMAND_LINE: &str = "net/minecraftforge/installer/SimpleInstaller.class";

#[async_trait]
impl ResolveAddon for ForgeAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let app = context.app;
        let minecraft = context.minecraft_version()?;
        let declared = exact(&self.version).or(context.platform_version(PlatformKind::Forge));
        let version = match declared {
            Some(version) => version.to_owned(),
            None => latest_forge(app, minecraft).await?,
        };
        let named = format!("Forge {version} for Minecraft {minecraft}");

        let maven =
            ForgeMavenClient::with_base_url(app.cached_http.clone(), &app.api_urls.forge_maven);
        let installer = maven.published_installer(minecraft, &version).await?;
        let installer = installer.ok_or_else(|| ProviderError::NoInstaller {
            loader: named.clone(),
        })?;
        let (installer, object) = context.pin_installer(installer).await?;
        if self.install == InstallKind::Client && !installs_a_client(app, &installer, &object)? {
            return Err(ProviderError::NoClientInstall { loader: named });
        }

        let package = package_from_installer(installer, self.install)?;
        let resolved = AddonSource::Forge(Self {
            install: self.install,
            version: Some(version),
        });

        Ok(Resolved::new(resolved, package))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let mut asked_about: Vec<Platform> = written_platform(platforms, PlatformKind::Minecraft)
            .into_iter()
            .collect();
        if exact(&self.version).is_none() {
            asked_about.extend(written_platform(platforms, PlatformKind::Forge));
        }

        asked_about
    }

    fn packages_from_lock(
        &self,
        entry: &Entry,
        _platforms: &[Platform],
    ) -> Option<Vec<ResolvedPackage>> {
        let package = package_from_installer(entry.input_download()?, self.install).ok()?;

        Some(vec![package])
    }
}

/// Forge installers from before the `--installClient` option can only install a client from
/// their window.
fn installs_a_client(
    ctx: &AppContext,
    installer: &DownloadAddon,
    object: &StoredObject,
) -> Result<bool, ProviderError> {
    let unreadable = |source| ProviderError::UnreadableInstaller {
        installer: installer.path.to_string(),
        source,
    };

    let file = ctx.store.objects().open(&object.key)?;
    let mut archive = ZipArchive::new(file).map_err(unreadable)?;
    let mut class = Vec::new();
    match archive.by_name(INSTALLER_COMMAND_LINE) {
        Ok(mut entry) => entry
            .read_to_end(&mut class)
            .map_err(|error| unreadable(error.into()))?,
        Err(ZipError::FileNotFound) => return Ok(false),
        Err(error) => return Err(unreadable(error)),
    };

    Ok(class
        .windows(b"installClient".len())
        .any(|window| window == b"installClient"))
}
