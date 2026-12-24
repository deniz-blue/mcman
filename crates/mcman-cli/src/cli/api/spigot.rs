use clap::Subcommand;
use mcman_api::spiget::SpigetClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

const VERSIONS_LISTED: u32 = 25;

#[derive(Debug, Subcommand)]
pub enum SpigotCommand {
    /// SpigotMC resource
    Resource {
        /// Resource ID
        resource: u64,
    },
    /// Versions of a resource, newest first
    Versions {
        /// Resource ID
        resource: u64,
    },
    /// Version of a resource
    Version {
        /// Resource ID
        resource: u64,
        /// Version ID
        version: u64,
    },
}

impl SpigotCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = SpigetClient::new(http);

        match self {
            Self::Resource { resource } => {
                let found = client.resource(resource).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("SpigotMC resource `{resource}`")))?;
                ApiResponse::json(&found)
            }
            Self::Versions { resource } => {
                let found = client.newest_versions(resource, VERSIONS_LISTED).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("SpigotMC resource `{resource}`")))?;
                ApiResponse::json(&found)
            }
            Self::Version { resource, version } => {
                let found = client.version(resource, version).await?;
                let found = found
                    .ok_or_else(|| NotFound(format!("SpigotMC version `{resource} {version}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
