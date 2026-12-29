use clap::Subcommand;
use mcman_api::papermc::PaperMcClient;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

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
            Self::Versions { project } => ApiResponse::found(
                client.versions(&project).await?,
                format!("PaperMC project `{project}`"),
            ),
            Self::Builds { project, version } => ApiResponse::found(
                client.builds(&project, &version).await?,
                format!("PaperMC version `{project} {version}`"),
            ),
            Self::Build {
                project,
                version,
                build,
            } => ApiResponse::found(
                client.build(&project, &version, &build).await?,
                format!("PaperMC build `{project} {version} {build}`"),
            ),
        }
    }
}
