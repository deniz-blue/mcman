use async_trait::async_trait;
use futures::future::try_join_all;
use mcman_api::{
    fabric::{FabricLibrary, FabricMetaClient},
    maven::MavenClient,
    mojang::MojangClient,
    ApiError,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, fabric::FabricAddon, install::InstallKind, AddonSource},
    lockfile::File,
    platform::{Platform, PlatformKind},
    version::LATEST,
};

use crate::{
    addon::{exact, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    context::AppContext,
    error::ProviderError,
};

#[async_trait]
impl ResolveAddon for FabricAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let app = context.app;
        let lookup = FabricLookup {
            context,
            addon: self,
            minecraft: context.minecraft_version()?,
            client: FabricMetaClient::with_base_url(
                app.cached_http.clone(),
                &app.api_urls.fabric_meta,
            ),
        };

        let loader = lookup.loader().await?;
        let (installer, output) = match self.install {
            InstallKind::Server => {
                let installer = lookup.installer().await?;
                let launcher = lookup.server_launcher(&loader, &installer).await?;

                (Some(installer), vec![File::from(&launcher)])
            }
            InstallKind::Client => (None, lookup.client_files(&loader).await?),
        };
        let resolved = AddonSource::Fabric(Self {
            install: self.install,
            loader: Some(loader),
            installer,
        });

        Ok(ResolvedAddon::new(resolved, output))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let mut asked_about: Vec<Platform> = written_platform(platforms, PlatformKind::Minecraft)
            .into_iter()
            .collect();
        if exact(&self.loader).is_none() {
            asked_about.extend(written_platform(platforms, PlatformKind::Fabric));
        }

        asked_about
    }
}

struct FabricLookup<'a> {
    context: &'a ResolveContext<'a>,
    addon: &'a FabricAddon,
    minecraft: &'a str,
    client: FabricMetaClient,
}

impl FabricLookup<'_> {
    async fn loader(&self) -> Result<String, ProviderError> {
        let declared = self.context.platform_version(PlatformKind::Fabric);
        if let Some(loader) = exact(&self.addon.loader).or(declared) {
            return Ok(loader.to_owned());
        }
        let published = self.client.loader_versions().await?;
        let latest = published.into_iter().find(|loader| loader.stable);

        latest
            .map(|loader| loader.version)
            .ok_or_else(no_stable_version)
    }

    async fn installer(&self) -> Result<String, ProviderError> {
        if let Some(installer) = exact(&self.addon.installer) {
            return Ok(installer.to_owned());
        }
        let published = self.client.installer_versions().await?;
        let latest = published.into_iter().find(|installer| installer.stable);

        latest
            .map(|installer| installer.version)
            .ok_or_else(no_stable_version)
    }

    async fn server_launcher(
        &self,
        loader: &str,
        installer: &str,
    ) -> Result<DownloadAddon, ProviderError> {
        let minecraft = self.minecraft;
        let request = DownloadAddon {
            url: self
                .client
                .server_launcher_url(minecraft, loader, installer),
            path: RelativePath::parse(&format!(
                "fabric-server-mc.{minecraft}-loader.{loader}-launcher.{installer}.jar"
            ))?,
            checksums: None,
            size: None,
        };
        self.context.pin_download(&request).await
    }

    async fn client_files(&self, loader: &str) -> Result<Vec<File>, ProviderError> {
        let document = self
            .client
            .client_profile_document(self.minecraft, loader)
            .await?;
        let id = &document.profile.id;
        let profile = File::at(RelativePath::parse(&format!("versions/{id}/{id}.json"))?);
        let libraries = document.profile.libraries.iter();
        let libraries = try_join_all(libraries.map(|library| self.pin_library(library))).await?;

        let libraries = libraries.iter().map(File::from);

        Ok([profile].into_iter().chain(libraries).collect())
    }

    async fn pin_library(&self, library: &FabricLibrary) -> Result<DownloadAddon, ProviderError> {
        let http = self.context.app.cached_http.clone();
        let url = MavenClient::new(http, &library.url).artifact_url(&library.name);
        let checksums = library
            .checksums()
            .map_err(|source| ApiError::InvalidChecksum {
                url: url.clone(),
                source,
            })?;
        let request = DownloadAddon {
            url,
            path: RelativePath::parse(&format!("libraries/{}", library.name.path()))?,
            checksums,
            size: library.size,
        };

        self.context.pin_download(&request).await
    }
}

impl AppContext {
    pub(crate) async fn fabric_profile_text(
        &self,
        minecraft: &str,
        loader: &str,
    ) -> Result<String, ProviderError> {
        let meta =
            FabricMetaClient::with_base_url(self.cached_http.clone(), &self.api_urls.fabric_meta);
        let mut document = meta.client_profile_document(minecraft, loader).await?;
        let mojang =
            MojangClient::with_base_url(self.cached_http.clone(), &self.api_urls.mojang_meta);
        let released = mojang.version_manifest().await?;
        let released = released
            .find(minecraft)
            .map(|version| version.release_time.clone())
            .ok_or_else(|| ProviderError::NoMatchingVersion {
                requested: minecraft.to_owned(),
            })?;
        // Fabric's meta server puts the time of each request in both of these.
        for key in ["releaseTime", "time"] {
            document.json[key] = released.as_str().into();
        }

        Ok(document.json.to_string())
    }
}

fn no_stable_version() -> ProviderError {
    ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    }
}
