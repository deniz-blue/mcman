use clap::Subcommand;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::api::mojang::MojangClient;

#[derive(Debug, Subcommand)]
pub enum MojangCommand {
    /// Every release and snapshot, and the latest of each
    Versions,
}

impl MojangCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Versions => Ok(MojangClient::new(http).version_manifest().await?),
        }
    }
}
