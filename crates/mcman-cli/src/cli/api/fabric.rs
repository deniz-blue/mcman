use clap::Subcommand;
use mcman_api::fabric::FabricMetaClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

#[derive(Debug, Subcommand)]
pub enum FabricCommand {
    /// Every loader version, newest first
    Loaders,
}

impl FabricCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Loaders => Ok(FabricMetaClient::new(http).loader_versions().await?),
        }
    }
}
