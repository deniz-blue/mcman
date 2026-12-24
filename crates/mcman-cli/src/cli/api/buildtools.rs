use clap::Subcommand;
use mcman_api::buildtools::BuildToolsClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

#[derive(Debug, Subcommand)]
pub enum BuildToolsCommand {
    /// BuildTools build of a Minecraft version
    Version {
        /// Minecraft version
        minecraft: String,
    },
}

impl BuildToolsCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Version { minecraft } => {
                let found = BuildToolsClient::new(http).version(&minecraft).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("BuildTools version `{minecraft}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
