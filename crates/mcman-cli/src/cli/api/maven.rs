use clap::Subcommand;
use mcman_api::maven::MavenClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum MavenCommand {
    /// Versions of a Maven artifact
    Metadata {
        /// Repository URL, e.g. https://repo.maven.apache.org/maven2
        repository: String,
        /// Group id, e.g. net.neoforged
        group: String,
        /// Artifact id, e.g. neoforge
        artifact: String,
        /// Print the XML as it comes
        #[arg(long)]
        xml: bool,
    },
}

impl MavenCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Metadata {
                repository,
                group,
                artifact,
                xml,
            } => {
                let client = MavenClient::new(http, repository);

                if xml {
                    return Ok(ApiResponse::Xml(
                        client.metadata_xml(&group, &artifact).await?,
                    ));
                }

                ApiResponse::json(&client.metadata(&group, &artifact).await?)
            }
        }
    }
}
