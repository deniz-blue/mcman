use clap::Subcommand;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::api::quilt::QuiltMetaClient;

#[derive(Debug, Subcommand)]
pub enum QuiltCommand {
    /// Every loader version, newest first
    Loaders,
}

impl QuiltCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Loaders => Ok(QuiltMetaClient::new(http).loader_versions().await?),
        }
    }
}
