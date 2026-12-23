use clap::Subcommand;
use mcman_api::quilt::QuiltMetaClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum QuiltCommand {
    /// All Quilt loader versions, latest first
    Loaders,
}

impl QuiltCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Loaders => {
                ApiResponse::json(&QuiltMetaClient::new(http).loader_versions().await?)
            }
        }
    }
}
