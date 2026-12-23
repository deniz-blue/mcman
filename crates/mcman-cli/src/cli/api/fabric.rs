use clap::Subcommand;
use mcman_api::fabric::FabricMetaClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum FabricCommand {
    /// All Fabric loader versions, latest first
    Loaders,
}

impl FabricCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Loaders => {
                ApiResponse::json(&FabricMetaClient::new(http).loader_versions().await?)
            }
        }
    }
}
