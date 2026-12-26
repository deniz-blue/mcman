use std::io::Read;

use mcman_api::forge::ForgeMavenClient;
use mcman_model::{
    addons::{forge::ForgeAddon, install::InstallKind},
    package::source::download::Download,
    platform::{minecraft::MinecraftPlatform, Platform},
};
use mcman_output::TaskHandle;
use mcman_store::StoredObject;
use zip::{result::ZipError, ZipArchive};

use crate::{
    context::AppContext,
    resolve::{
        addon::{
            exact,
            installer::{package_from_installer, pin_installer},
        },
        platform::latest_forge,
        FetchedThisRun, ProviderError, Resolved,
    },
};

const INSTALLER_COMMAND_LINE: &str = "net/minecraftforge/installer/SimpleInstaller.class";

pub async fn resolve(
    ctx: &AppContext,
    addon: &ForgeAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<ForgeAddon>, ProviderError> {
    let minecraft =
        MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?;
    let version = match exact(&addon.version).or_else(|| platform_loader(platforms)) {
        Some(version) => version.to_owned(),
        None => latest_forge(ctx, minecraft).await?,
    };
    let named = format!("Forge {version} for Minecraft {minecraft}");

    let installer =
        ForgeMavenClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.forge_maven)
            .published_installer(minecraft, &version)
            .await?
            .ok_or_else(|| ProviderError::NoInstaller {
                loader: named.clone(),
            })?;
    let (installer, object) = pin_installer(ctx, installer, this_run, parent).await?;
    if addon.install == InstallKind::Client && !installs_a_client(ctx, &installer, &object)? {
        return Err(ProviderError::NoClientInstall { loader: named });
    }

    let package = package_from_installer(installer, addon.install)?;
    let resolved = ForgeAddon {
        install: addon.install,
        version: Some(version),
    };

    Ok(Resolved::new(resolved, package))
}

/// Forge installers from before the `--installClient` option can only install a client from
/// their window.
fn installs_a_client(
    ctx: &AppContext,
    installer: &Download,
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

fn platform_loader(platforms: &[Platform]) -> Option<&str> {
    platforms.iter().find_map(|platform| match platform {
        Platform::Forge(forge) => exact(&forge.loader),
        _ => None,
    })
}
