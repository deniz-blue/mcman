use clap::{Subcommand, ValueEnum};
use mcman_api::hangar::{HangarClient, HangarPlatform};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum HangarCommand {
    /// Hangar project
    Project {
        /// Project name
        project: String,
    },
    /// Versions of a Hangar project, latest first
    Versions {
        /// Project name
        project: String,
        /// Server software the plugin runs on
        #[arg(long, value_enum, default_value_t = HangarPlatformArg::Paper)]
        platform: HangarPlatformArg,
        /// Restrict to a Minecraft version, or a Velocity or Waterfall version
        #[arg(long, value_name = "VERSION")]
        game_version: Option<String>,
    },
    /// Hangar version
    Version {
        /// Project name
        project: String,
        /// Version name
        version: String,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum HangarPlatformArg {
    Paper,
    Velocity,
    Waterfall,
}

impl From<HangarPlatformArg> for HangarPlatform {
    fn from(platform: HangarPlatformArg) -> Self {
        match platform {
            HangarPlatformArg::Paper => Self::Paper,
            HangarPlatformArg::Velocity => Self::Velocity,
            HangarPlatformArg::Waterfall => Self::Waterfall,
        }
    }
}

impl HangarCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = HangarClient::new(http);

        match self {
            Self::Project { project } => ApiResponse::found(
                client.project(&project).await?,
                format!("Hangar project `{project}`"),
            ),
            Self::Versions {
                project,
                platform,
                game_version,
            } => {
                let found = client
                    .versions(&project, platform.into(), game_version.as_deref())
                    .await?;
                ApiResponse::found(
                    found.map(|page| page.result),
                    format!("Hangar project `{project}`"),
                )
            }
            Self::Version { project, version } => ApiResponse::found(
                client.version(&project, &version).await?,
                format!("Hangar version `{project} {version}`"),
            ),
        }
    }
}
