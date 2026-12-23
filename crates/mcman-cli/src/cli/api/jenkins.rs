use clap::Subcommand;
use mcman_api::jenkins::{JenkinsClient, LAST_SUCCESSFUL_BUILD};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

#[derive(Debug, Subcommand)]
pub enum JenkinsCommand {
    /// One build of a job
    Build {
        /// Server URL
        url: String,
        /// Job name; a job in a folder is folder/job
        job: String,
        /// Build number, or a name like lastStableBuild
        #[arg(default_value = LAST_SUCCESSFUL_BUILD)]
        build: String,
    },
}

impl JenkinsCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Build { url, job, build } => {
                let found = JenkinsClient::new(http, url).build(&job, &build).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("Jenkins build `{job}/{build}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
