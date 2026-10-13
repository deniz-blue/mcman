use clap::Subcommand;
use mcman_api::mojang::MojangClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum MojangCommand {
    /// Every release and snapshot, and the latest of each
    Versions,
}

impl MojangCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Versions => ApiResponse::json(&MojangClient::new(http).version_manifest().await?),
        }
    }
}
