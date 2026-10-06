use clap::Subcommand;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::api::forge::ForgeClient;

#[derive(Debug, Subcommand)]
pub enum ForgeCommand {
    /// The latest and recommended build for each Minecraft version
    Promotions,
}

impl ForgeCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Promotions => Ok(ForgeClient::new(http).promotions().await?),
        }
    }
}
