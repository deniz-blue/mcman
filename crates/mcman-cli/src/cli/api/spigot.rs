use clap::Subcommand;
use mcman_api::spigot::SpigotClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

#[derive(Debug, Subcommand)]
pub enum SpigotCommand {
    /// Which BuildTools build a Minecraft version uses
    Version {
        /// Minecraft version, e.g. 1.21.1
        minecraft: String,
    },
}

impl SpigotCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Version { minecraft } => {
                let found = SpigotClient::new(http).version(&minecraft).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("Spigot version `{minecraft}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
