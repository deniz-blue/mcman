use clap::Subcommand;
use mcman_api::neoforge::NeoForgeClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum NeoForgeCommand {
    /// Every NeoForge version
    Versions {
        /// Print the XML as it comes
        #[arg(long)]
        xml: bool,
    },
}

impl NeoForgeCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = NeoForgeClient::new(http);

        match self {
            Self::Versions { xml: true } => Ok(ApiResponse::Xml(client.metadata_xml().await?)),
            Self::Versions { xml: false } => ApiResponse::json(&client.metadata().await?),
        }
    }
}
