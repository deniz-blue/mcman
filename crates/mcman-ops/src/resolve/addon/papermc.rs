use mcman_api::papermc::{PaperMcBuild, PaperMcChannel, PaperMcClient, SERVER_DOWNLOAD};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        download::DownloadAddon,
        papermc::{BuildChannel, PaperMcAddon},
    },
    package::ResolvedPackage,
    platform::{minecraft::MinecraftPlatform, Platform},
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{addon::exact, FetchedThisRun, ProviderError, Resolved},
};

const VELOCITY: &str = "velocity";

pub async fn resolve(
    ctx: &AppContext,
    addon: &PaperMcAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<PaperMcAddon>, ProviderError> {
    let client = PaperMcClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.papermc);
    let project = addon.project.as_str();
    let (platform_version, platform_build) = declared_by_platform(project, platforms);
    let version = match exact(&addon.version).or(platform_version) {
        Some(version) => Some(version),
        None if project == VELOCITY => None,
        None => {
            Some(MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?)
        }
    };

    let named_build = exact(&addon.build).or(platform_build);
    if let (Some(build), Some(_)) = (named_build, addon.channel) {
        return Err(ProviderError::ChannelWithBuild {
            project: project.to_owned(),
            build: build.to_owned(),
        });
    }
    let channel = addon.channel.unwrap_or_default();

    let (version, build) = match (version, named_build) {
        (Some(version), Some(build)) => (
            version.to_owned(),
            numbered_build(&client, project, version, build).await?,
        ),
        (Some(version), None) => {
            let build = latest_build(&client, project, version, channel)
                .await?
                .ok_or_else(|| no_build(project, version, channel))?;
            (version.to_owned(), build)
        }
        (None, None) => latest_version_with_a_build(&client, project, channel).await?,
        (None, Some(_)) => {
            return Err(ProviderError::BuildWithoutVersion {
                project: project.to_owned(),
            })
        }
    };

    let file = build
        .downloads
        .get(SERVER_DOWNLOAD)
        .ok_or_else(|| ProviderError::NoSuchFile {
            file: SERVER_DOWNLOAD.to_owned(),
        })?;
    let request = DownloadAddon {
        url: file.url.clone(),
        path: RelativePath::parse(&file.name)?,
        checksums: Some(Checksums::new(
            ChecksumAlgorithm::Sha256,
            file.checksums.sha256.clone(),
        )?),
        size: Some(file.size),
    };
    let download = this_run.pin_download(ctx, &request, parent).await?;
    let resolved = PaperMcAddon {
        project: addon.project.clone(),
        version: Some(version),
        build: Some(build.id.to_string()),
        channel: None,
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

fn declared_by_platform<'p>(
    project: &str,
    platforms: &'p [Platform],
) -> (Option<&'p str>, Option<&'p str>) {
    platforms
        .iter()
        .find_map(|platform| match platform {
            Platform::Paper(paper) if project == "paper" => Some((None, exact(&paper.build))),
            Platform::Folia(folia) if project == "folia" => Some((None, exact(&folia.build))),
            Platform::Velocity(velocity) if project == VELOCITY => {
                Some((exact(&velocity.version), exact(&velocity.build)))
            }
            _ => None,
        })
        .unwrap_or_default()
}

async fn numbered_build(
    client: &PaperMcClient,
    project: &str,
    version: &str,
    build: &str,
) -> Result<PaperMcBuild, ProviderError> {
    client
        .build(project, version, build)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "PaperMC build",
            name: format!("{project} {version} {build}"),
        })
}

fn no_build(project: &str, version: &str, channel: BuildChannel) -> ProviderError {
    let (wanted, way_out) = match channel {
        BuildChannel::Stable => (
            "stable build",
            "Set `channel=beta` or `channel=alpha`, or name a build with `build=`.",
        ),
        BuildChannel::Beta => (
            "stable or beta build",
            "Set `channel=alpha`, or name a build with `build=`.",
        ),
        BuildChannel::Alpha => ("build", "Set `version=` to a version that has one."),
    };

    ProviderError::NoStableBuild {
        project: project.into(),
        version: version.into(),
        wanted,
        way_out,
    }
}

async fn latest_build(
    client: &PaperMcClient,
    project: &str,
    version: &str,
    channel: BuildChannel,
) -> Result<Option<PaperMcBuild>, ProviderError> {
    let floor = match channel {
        BuildChannel::Stable => PaperMcChannel::Stable,
        BuildChannel::Beta => PaperMcChannel::Beta,
        BuildChannel::Alpha => PaperMcChannel::Alpha,
    };
    let builds = client
        .builds(project, version)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "PaperMC version",
            name: format!("{project} {version}"),
        })?;

    Ok(builds
        .into_iter()
        .find(|build| build.channel.is_at_least(floor)))
}

async fn latest_version_with_a_build(
    client: &PaperMcClient,
    project: &str,
    channel: BuildChannel,
) -> Result<(String, PaperMcBuild), ProviderError> {
    let versions = client
        .versions(project)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "PaperMC project",
            name: project.to_owned(),
        })?;

    for listed in versions {
        let version = listed.version.id;
        if let Some(build) = latest_build(client, project, &version, channel).await? {
            return Ok((version, build));
        }
    }

    Err(ProviderError::NoMatchingVersion {
        requested: LATEST.to_owned(),
    })
}
