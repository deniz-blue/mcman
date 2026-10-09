use clap::Subcommand;
use mcman_api::spigot::SpigotClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::cli::api::NotFound;

#[derive(Debug, Subcommand)]
pub enum SpigotCommand {
    /// The BuildTools build for a Minecraft version
    Version {
        /// Minecraft version, e.g. 1.21.1
        minecraft: String,
    },
}

impl SpigotCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Version { minecraft } => {
                let found = SpigotClient::new(http).version(&minecraft).await?;
                Ok(found.ok_or_else(|| NotFound(format!("Spigot version `{minecraft}`")))?)
            }
        }
    }
}
