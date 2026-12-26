use futures::future::try_join_all;
use mcman_api::{
    fabric::{FabricLibrary, FabricMetaClient, FabricProfileDocument},
    maven::MavenClient,
    mojang::MojangClient,
    ApiError,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, fabric::FabricAddon, install::InstallKind},
    package::{
        source::{download::Download, text::TextInput, PinnedInput},
        ResolvedPackage,
    },
    platform::{minecraft::MinecraftPlatform, Platform},
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{addon::exact, FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &FabricAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<FabricAddon>, ProviderError> {
    let minecraft =
        MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?;
    let client =
        FabricMetaClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.fabric_meta);
    let loader = match exact(&addon.loader).or_else(|| platform_loader(platforms)) {
        Some(loader) => loader.to_owned(),
        None => latest_stable_loader(&client).await?,
    };

    let (installer, package) = match addon.install {
        InstallKind::Server => {
            let installer = match exact(&addon.installer) {
                Some(installer) => installer.to_owned(),
                None => latest_stable_installer(&client).await?,
            };
            let request = DownloadAddon {
                url: client.server_launcher_url(minecraft, &loader, &installer),
                path: RelativePath::parse(&format!(
                    "fabric-server-mc.{minecraft}-loader.{loader}-launcher.{installer}.jar"
                ))?,
                checksums: None,
                size: None,
            };
            let download = this_run.pin_download(ctx, &request, parent).await?;

            (Some(installer), ResolvedPackage::from(download))
        }
        InstallKind::Client => {
            let mut document = client.client_profile_document(minecraft, &loader).await?;
            // Fabric's meta server puts the time of each request in both of these.
            let released = minecraft_release_time(ctx, minecraft).await?;
            for key in ["releaseTime", "time"] {
                document.json[key] = released.as_str().into();
            }
            let package = launcher_version(ctx, document, this_run, parent).await?;

            (None, package)
        }
    };
    let resolved = FabricAddon {
        install: addon.install,
        loader: Some(loader),
        installer,
    };

    Ok(Resolved::new(resolved, package))
}

async fn minecraft_release_time(
    ctx: &AppContext,
    minecraft: &str,
) -> Result<String, ProviderError> {
    let manifest = MojangClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.mojang_meta)
        .version_manifest()
        .await?;

    manifest
        .find(minecraft)
        .map(|version| version.release_time.clone())
        .ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: minecraft.to_owned(),
        })
}

async fn launcher_version(
    ctx: &AppContext,
    document: FabricProfileDocument,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ProviderError> {
    let id = &document.profile.id;
    let description = TextInput {
        path: RelativePath::parse(&format!("versions/{id}/{id}.json"))?,
        contents: document.json.to_string(),
    };
    let libraries = try_join_all(
        document
            .profile
            .libraries
            .iter()
            .map(|library| pin_library(ctx, library, this_run, parent)),
    )
    .await?;

    let mut inputs = vec![PinnedInput::Text(description)];
    inputs.extend(libraries.into_iter().map(PinnedInput::Download));

    Ok(ResolvedPackage {
        inputs,
        ..ResolvedPackage::default()
    })
}

async fn pin_library(
    ctx: &AppContext,
    library: &FabricLibrary,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Download, ProviderError> {
    let url = MavenClient::new(ctx.cached_http.clone(), &library.url).artifact_url(&library.name);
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

    this_run.pin_download(ctx, &request, parent).await
}

fn platform_loader(platforms: &[Platform]) -> Option<&str> {
    platforms.iter().find_map(|platform| match platform {
        Platform::Fabric(fabric) => exact(&fabric.loader),
        _ => None,
    })
}

async fn latest_stable_loader(client: &FabricMetaClient) -> Result<String, ProviderError> {
    client
        .loader_versions()
        .await?
        .into_iter()
        .find(|loader| loader.stable)
        .map(|loader| loader.version)
        .ok_or_else(no_stable_version)
}

async fn latest_stable_installer(client: &FabricMetaClient) -> Result<String, ProviderError> {
    client
        .installer_versions()
        .await?
        .into_iter()
        .find(|installer| installer.stable)
        .map(|installer| installer.version)
        .ok_or_else(no_stable_version)
}

fn no_stable_version() -> ProviderError {
    ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    }
}
