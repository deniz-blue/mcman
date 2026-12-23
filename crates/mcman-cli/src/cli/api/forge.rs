use clap::Subcommand;
use mcman_api::forge::ForgeClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum ForgeCommand {
    /// Latest and recommended Forge versions for each Minecraft version
    Promotions,
}

impl ForgeCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Promotions => ApiResponse::json(&ForgeClient::new(http).promotions().await?),
        }
    }
}
