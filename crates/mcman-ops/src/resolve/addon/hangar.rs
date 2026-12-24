use mcman_api::hangar::{HangarClient, HangarPlatform, HangarVersion};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, hangar::HangarAddon},
    package::ResolvedPackage,
    platform::{minecraft::MinecraftPlatform, Platform},
    project_kind::ProjectKind,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::{exact, mod_or_plugin_folder, no_build},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &HangarAddon,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<HangarAddon>, ProviderError> {
    if mod_or_plugin_folder(folder) == Some(ProjectKind::Mod) {
        let way_out = "Hangar only has plugins, so move it to `plugins/`.";

        return Err(no_build(folder, ProjectKind::Mod, &addon.project, way_out));
    }

    let platform = hangar_platform(platforms).ok_or(ProviderError::PlatformRequired)?;
    let client = HangarClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.hangar);
    let project = addon.project.as_str();
    let version = match exact(&addon.version) {
        Some(version) => numbered_version(&client, project, version).await?,
        None => {
            let minecraft = MinecraftPlatform::version_in(platforms)
                .filter(|_| platform == HangarPlatform::Paper);
            newest_release(&client, project, platform, minecraft).await?
        }
    };

    let name = format!("{project} {}", version.name);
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
    let download = this_run.pin_download(ctx, &request, parent).await?;
    let resolved = HangarAddon {
        project: addon.project.clone(),
        version: Some(version.name),
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

fn hangar_platform(platforms: &[Platform]) -> Option<HangarPlatform> {
    platforms.iter().find_map(|platform| match platform {
        Platform::Velocity(_) => Some(HangarPlatform::Velocity),
        Platform::BungeeCord(_) => Some(HangarPlatform::Waterfall),
        Platform::Paper(_)
        | Platform::Purpur(_)
        | Platform::Folia(_)
        | Platform::Spigot(_)
        | Platform::Bukkit(_) => Some(HangarPlatform::Paper),
        _ => None,
    })
}

async fn numbered_version(
    client: &HangarClient,
    project: &str,
    version: &str,
) -> Result<HangarVersion, ProviderError> {
    client
        .version(project, version)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Hangar version",
            name: format!("{project} {version}"),
        })
}

async fn newest_release(
    client: &HangarClient,
    project: &str,
    platform: HangarPlatform,
    minecraft: Option<&str>,
) -> Result<HangarVersion, ProviderError> {
    client
        .newest_release(project, platform, minecraft)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Hangar project",
            name: project.to_owned(),
        })?
        .result
        .into_iter()
        .next()
        .ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: LATEST.to_owned(),
        })
}
