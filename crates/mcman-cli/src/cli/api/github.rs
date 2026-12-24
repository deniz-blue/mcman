use clap::Subcommand;
use mcman_api::github::GitHubClient;
use mcman_ops::resolve::addon::github::owner_and_name;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    cli::api::{ApiResponse, NotFound},
    config::Config,
};

#[derive(Debug, Subcommand)]
pub enum GitHubCommand {
    /// GitHub repository
    Repository {
        /// Repository as `owner/name`
        repository: String,
    },
    /// Releases of a GitHub repository, latest first
    Releases {
        /// Repository as `owner/name`
        repository: String,
    },
    /// GitHub release
    Release {
        /// Repository as `owner/name`
        repository: String,
        /// Release tag [default: latest release]
        tag: Option<String>,
    },
}

impl GitHubCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = GitHubClient::new(http, Config::load()?.github_token);

        match self {
            Self::Repository { repository } => {
                let (owner, name) = owner_and_name(&repository)?;
                let found = client.repository(owner, name).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("GitHub repository `{repository}`")))?;
                ApiResponse::json(&found)
            }
            Self::Releases { repository } => {
                let (owner, name) = owner_and_name(&repository)?;
                let found = client.releases(owner, name).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("GitHub repository `{repository}`")))?;
                ApiResponse::json(&found)
            }
            Self::Release { repository, tag } => {
                let (owner, name) = owner_and_name(&repository)?;
                let found = match &tag {
                    Some(tag) => client.release_by_tag(owner, name, tag).await?,
                    None => client.latest_release(owner, name).await?,
                };
                let tag = tag.as_deref().unwrap_or("latest");
                let found = found
                    .ok_or_else(|| NotFound(format!("GitHub release `{repository} {tag}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
