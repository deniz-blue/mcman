use clap::Subcommand;
use mcman_api::jenkins::{JenkinsClient, LAST_SUCCESSFUL_BUILD};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::ApiResponse;

#[derive(Debug, Subcommand)]
pub enum JenkinsCommand {
    /// Jenkins build
    Build {
        /// Jenkins server URL
        url: String,
        /// Job name, or `folder/job`
        job: String,
        /// Build number or name, such as `lastStableBuild`
        #[arg(default_value = LAST_SUCCESSFUL_BUILD)]
        build: String,
    },
}

impl JenkinsCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        match self {
            Self::Build { url, job, build } => ApiResponse::found(
                JenkinsClient::new(http, url).build(&job, &build).await?,
                format!("Jenkins build `{job}/{build}`"),
            ),
        }
    }
}
