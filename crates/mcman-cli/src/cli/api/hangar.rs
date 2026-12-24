use clap::{Subcommand, ValueEnum};
use mcman_api::hangar::{HangarClient, HangarPlatform};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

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
        #[arg(long, value_enum, default_value_t = Platform::Paper)]
        platform: Platform,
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
pub enum Platform {
    Paper,
    Velocity,
    Waterfall,
}

impl From<Platform> for HangarPlatform {
    fn from(platform: Platform) -> Self {
        match platform {
            Platform::Paper => Self::Paper,
            Platform::Velocity => Self::Velocity,
            Platform::Waterfall => Self::Waterfall,
        }
    }
}

impl HangarCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = HangarClient::new(http);

        match self {
            Self::Project { project } => {
                let found = client.project(&project).await?;
                let found = found.ok_or_else(|| NotFound(format!("Hangar project `{project}`")))?;
                ApiResponse::json(&found)
            }
            Self::Versions {
                project,
                platform,
                game_version,
            } => {
                let found = client
                    .versions(&project, platform.into(), game_version.as_deref())
                    .await?;
                let found = found.ok_or_else(|| NotFound(format!("Hangar project `{project}`")))?;
                ApiResponse::json(&found.result)
            }
            Self::Version { project, version } => {
                let found = client.version(&project, &version).await?;
                let found = found
                    .ok_or_else(|| NotFound(format!("Hangar version `{project} {version}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
