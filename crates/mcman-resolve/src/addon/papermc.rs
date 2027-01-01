use async_trait::async_trait;
use mcman_api::papermc::{PaperMcBuild, PaperMcChannel, PaperMcClient, SERVER_DOWNLOAD};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{channel::Channel, download::DownloadAddon, papermc::PaperMcAddon, AddonSource},
    package::ResolvedPackage,
    platform::{Platform, PlatformKind},
    version::LATEST,
};

use crate::{
    addon::{exact, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

const VELOCITY: &str = "velocity";

#[async_trait]
impl ResolveAddon for PaperMcAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let app = context.app;
        let lookup = PaperMcLookup {
            context,
            addon: self,
            client: PaperMcClient::with_base_url(app.cached_http.clone(), &app.api_urls.papermc),
        };

        let (version, build) = lookup.version_and_build().await?;
        let download = context.pin_download(&server_download(&build)?).await?;
        let resolved = AddonSource::PaperMc(Self {
            project: self.project.clone(),
            version: Some(version),
            build: Some(build.id.to_string()),
            channel: None,
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let version_unwritten = exact(&self.version).is_none();
        let build_unwritten = exact(&self.build).is_none();
        let own = platforms.iter().find(|platform| {
            matches!(
                (platform.kind, self.project.as_str()),
                (PlatformKind::Paper, "paper")
                    | (PlatformKind::Folia, "folia")
                    | (PlatformKind::Velocity, VELOCITY)
            )
        });
        let mut asked_about = Vec::new();
        if version_unwritten && self.project != VELOCITY {
            asked_about.extend(written_platform(platforms, PlatformKind::Minecraft));
        }
        if let Some(own) = own {
            let used = Platform {
                kind: own.kind,
                version: own
                    .version
                    .clone()
                    .filter(|_| version_unwritten && self.project == VELOCITY),
                build: own.build.clone().filter(|_| build_unwritten),
            };
            if used.version.is_some() || used.build.is_some() {
                asked_about.push(used);
            }
        }

        asked_about
    }
}

fn server_download(build: &PaperMcBuild) -> Result<DownloadAddon, ProviderError> {
    let file = build
        .downloads
        .get(SERVER_DOWNLOAD)
        .ok_or_else(|| ProviderError::NoSuchFile {
            file: SERVER_DOWNLOAD.to_owned(),
        })?;
    let digest = file.checksums.sha256.clone();

    Ok(DownloadAddon {
        url: file.url.clone(),
        path: RelativePath::parse(&file.name)?,
        checksums: Some(Checksums::new(ChecksumAlgorithm::Sha256, digest)?),
        size: Some(file.size),
    })
}

struct PaperMcLookup<'a> {
    context: &'a ResolveContext<'a>,
    addon: &'a PaperMcAddon,
    client: PaperMcClient,
}

impl<'a> PaperMcLookup<'a> {
    async fn version_and_build(&self) -> Result<(String, PaperMcBuild), ProviderError> {
        match (self.version()?, self.build()?) {
            (Some(version), Some(build)) => {
                let build = self.numbered_build(version, build).await?;

                Ok((version.to_owned(), build))
            }
            (Some(version), None) => {
                let build = self.latest_build(version).await?;
                let build = build.ok_or_else(|| self.no_build(version))?;

                Ok((version.to_owned(), build))
            }
            (None, None) => self.latest_version_with_a_build().await,
            (None, Some(_)) => Err(ProviderError::BuildWithoutVersion {
                project: self.addon.project.clone(),
            }),
        }
    }

    fn version(&self) -> Result<Option<&'a str>, ProviderError> {
        let (declared, _) = self.declared_by_platform();

        match exact(&self.addon.version).or(declared) {
            Some(version) => Ok(Some(version)),
            None if self.addon.project == VELOCITY => Ok(None),
            None => self.context.minecraft_version().map(Some),
        }
    }

    fn build(&self) -> Result<Option<&'a str>, ProviderError> {
        let (_, declared) = self.declared_by_platform();

        match (exact(&self.addon.build).or(declared), self.addon.channel) {
            (Some(build), Some(_)) => Err(ProviderError::ChannelWithBuild {
                project: self.addon.project.clone(),
                build: build.to_owned(),
            }),
            (build, _) => Ok(build),
        }
    }

    fn declared_by_platform(&self) -> (Option<&'a str>, Option<&'a str>) {
        let project = self.addon.project.as_str();

        self.context
            .platforms
            .iter()
            .find_map(|platform| match platform.kind {
                PlatformKind::Paper if project == "paper" => Some((None, exact(&platform.build))),
                PlatformKind::Folia if project == "folia" => Some((None, exact(&platform.build))),
                PlatformKind::Velocity if project == VELOCITY => {
                    Some((exact(&platform.version), exact(&platform.build)))
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn channel(&self) -> Channel {
        self.addon.channel.unwrap_or_default()
    }

    async fn numbered_build(
        &self,
        version: &str,
        build: &str,
    ) -> Result<PaperMcBuild, ProviderError> {
        let project = &self.addon.project;
        let found = self.client.build(project, version, build).await?;

        found.ok_or_else(|| {
            ProviderError::NotFound {
                kind: "PaperMC build",
                name: format!("{project} {version} {build}"),
            }
            .suggesting_channel(version)
        })
    }

    async fn latest_build(&self, version: &str) -> Result<Option<PaperMcBuild>, ProviderError> {
        let project = &self.addon.project;
        let floor = match self.channel() {
            Channel::Release => PaperMcChannel::Stable,
            Channel::Beta => PaperMcChannel::Beta,
            Channel::Alpha => PaperMcChannel::Alpha,
        };
        let builds = self.client.builds(project, version).await?;
        let builds = builds.ok_or_else(|| {
            ProviderError::NotFound {
                kind: "PaperMC version",
                name: format!("{project} {version}"),
            }
            .suggesting_channel(version)
        })?;

        Ok(builds
            .into_iter()
            .find(|build| build.channel.is_at_least(floor)))
    }

    async fn latest_version_with_a_build(&self) -> Result<(String, PaperMcBuild), ProviderError> {
        let project = &self.addon.project;
        let versions = self.client.versions(project).await?;
        let versions = versions.ok_or_else(|| ProviderError::NotFound {
            kind: "PaperMC project",
            name: project.clone(),
        })?;

        for listed in versions {
            let version = listed.version.id;
            if let Some(build) = self.latest_build(&version).await? {
                return Ok((version, build));
            }
        }

        Err(ProviderError::NoMatchingVersion {
            requested: LATEST.to_owned(),
        })
    }

    fn no_build(&self, version: &str) -> ProviderError {
        let (wanted, way_out) = match self.channel() {
            Channel::Release => (
                "release build",
                "Set `channel=beta` or `channel=alpha`, or name a build with `build=`.",
            ),
            Channel::Beta => (
                "release or beta build",
                "Set `channel=alpha`, or name a build with `build=`.",
            ),
            Channel::Alpha => ("build", "Set `version=` to a version that has one."),
        };

        ProviderError::NoBuildInChannel {
            project: self.addon.project.as_str().into(),
            version: version.into(),
            wanted,
            way_out,
        }
    }
}
