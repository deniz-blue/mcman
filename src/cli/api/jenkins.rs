use clap::Subcommand;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::{
    api::jenkins::{JenkinsClient, LAST_SUCCESSFUL_BUILD},
    cli::api::NotFound,
};

#[derive(Debug, Subcommand)]
pub enum JenkinsCommand {
    /// One build of a job
    Build {
        /// Server URL
        url: String,
        /// Job name; a job in a folder is folder/job
        job: String,
        /// Build number or permalink
        #[arg(default_value = LAST_SUCCESSFUL_BUILD)]
        build: String,
        /// Jenkins' tree filter, e.g. number,url,artifacts[fileName]
        #[arg(long)]
        tree: Option<String>,
    },
}

impl JenkinsCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        match self {
            Self::Build {
                url,
                job,
                build,
                tree,
            } => {
                let found = JenkinsClient::new(http, url)
                    .build(&job, &build, tree.as_deref())
                    .await?;
                Ok(found.ok_or_else(|| NotFound(format!("Jenkins build `{job}/{build}`")))?)
            }
        }
    }
}
