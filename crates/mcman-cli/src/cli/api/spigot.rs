use clap::Subcommand;
use mcman_api::spiget::SpigetClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

const VERSIONS_LISTED: u32 = 25;

#[derive(Debug, Subcommand)]
pub enum SpigotCommand {
    /// SpigotMC resource
    Resource {
        /// Resource ID
        resource: u64,
    },
    /// Versions of a resource, latest first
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
            Self::Resource { resource } => ApiResponse::found(
                client.resource(resource).await?,
                format!("SpigotMC resource `{resource}`"),
            ),
            Self::Versions { resource } => ApiResponse::found(
                client.newest_versions(resource, VERSIONS_LISTED).await?,
                format!("SpigotMC resource `{resource}`"),
            ),
            Self::Version { resource, version } => ApiResponse::found(
                client.version(resource, version).await?,
                format!("SpigotMC version `{resource} {version}`"),
            ),
        }
    }
}
