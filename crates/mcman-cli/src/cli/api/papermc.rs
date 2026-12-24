use clap::Subcommand;
use mcman_api::papermc::PaperMcClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

#[derive(Debug, Subcommand)]
pub enum PaperMcCommand {
    /// Versions of a PaperMC project, latest first
    Versions {
        /// Project, such as `paper` or `velocity`
        project: String,
    },
    /// Builds of a PaperMC version, latest first
    Builds {
        /// Project, such as `paper` or `velocity`
        project: String,
        /// Version of the project
        version: String,
    },
    /// PaperMC build
    Build {
        /// Project, such as `paper` or `velocity`
        project: String,
        /// Version of the project
        version: String,
        /// Build number
        #[arg(default_value = "latest")]
        build: String,
    },
}

impl PaperMcCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = PaperMcClient::new(http);

        match self {
            Self::Versions { project } => {
                let found = client.versions(&project).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("PaperMC project `{project}`")))?;
                ApiResponse::json(&found)
            }
            Self::Builds { project, version } => {
                let found = client.builds(&project, &version).await?;
                let found = found
                    .ok_or_else(|| NotFound(format!("PaperMC version `{project} {version}`")))?;
                ApiResponse::json(&found)
            }
            Self::Build {
                project,
                version,
                build,
            } => {
                let found = client.build(&project, &version, &build).await?;
                let found = found.ok_or_else(|| {
                    NotFound(format!("PaperMC build `{project} {version} {build}`"))
                })?;
                ApiResponse::json(&found)
            }
        }
    }
}
