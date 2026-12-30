use async_trait::async_trait;
use futures::future::try_join_all;
use mcman_api::{
    fabric::{FabricLibrary, FabricMetaClient, FabricProfileDocument},
    maven::MavenClient,
    mojang::MojangClient,
    ApiError,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, fabric::FabricAddon, install::InstallKind, AddonSource},
    package::{
        source::{download::Download, text::TextInput, PinnedInput},
        ResolvedPackage,
    },
    platform::PlatformKind,
    satisfies::LATEST,
};

use crate::resolve::{
    addon::{exact, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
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
        let (installer, package) = match self.install {
            InstallKind::Server => {
                let installer = lookup.installer().await?;
                let package = lookup.server_launcher(&loader, &installer).await?;

                (Some(installer), package)
            }
            InstallKind::Client => (None, lookup.client_profile(&loader).await?),
        };
        let resolved = AddonSource::Fabric(Self {
            install: self.install,
            loader: Some(loader),
            installer,
        });

        Ok(Resolved::new(resolved, package))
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
    ) -> Result<ResolvedPackage, ProviderError> {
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
        let download = self.context.pin_download(&request).await?;

        Ok(ResolvedPackage::from(download))
    }

    async fn client_profile(&self, loader: &str) -> Result<ResolvedPackage, ProviderError> {
        let mut document = self
            .client
            .client_profile_document(self.minecraft, loader)
            .await?;
        // Fabric's meta server puts the time of each request in both of these.
        let released = self.minecraft_release_time().await?;
        for key in ["releaseTime", "time"] {
            document.json[key] = released.as_str().into();
        }

        self.launcher_version(document).await
    }

    async fn minecraft_release_time(&self) -> Result<String, ProviderError> {
        let app = self.context.app;
        let client =
            MojangClient::with_base_url(app.cached_http.clone(), &app.api_urls.mojang_meta);
        let manifest = client.version_manifest().await?;
        let listed = manifest.find(self.minecraft);

        listed
            .map(|version| version.release_time.clone())
            .ok_or_else(|| ProviderError::NoMatchingVersion {
                requested: self.minecraft.to_owned(),
            })
    }

    async fn launcher_version(
        &self,
        document: FabricProfileDocument,
    ) -> Result<ResolvedPackage, ProviderError> {
        let id = &document.profile.id;
        let description = TextInput {
            path: RelativePath::parse(&format!("versions/{id}/{id}.json"))?,
            contents: document.json.to_string(),
        };
        let libraries = document.profile.libraries.iter();
        let libraries = try_join_all(libraries.map(|library| self.pin_library(library))).await?;

        let mut inputs = vec![PinnedInput::Text(description)];
        inputs.extend(libraries.into_iter().map(PinnedInput::Download));

        Ok(ResolvedPackage::of_inputs(inputs))
    }

    async fn pin_library(&self, library: &FabricLibrary) -> Result<Download, ProviderError> {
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

fn no_stable_version() -> ProviderError {
    ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    }
}
