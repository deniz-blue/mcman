use clap::Subcommand;
use mcman_api::github::GitHubClient;
use mcman_model::addons::github::RepositoryName;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::{cli::api::ApiResponse, config::Config};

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
                let name: RepositoryName = repository.parse()?;
                ApiResponse::found(
                    client.repository(name.owner(), name.name()).await?,
                    format!("GitHub repository `{repository}`"),
                )
            }
            Self::Releases { repository } => {
                let name: RepositoryName = repository.parse()?;
                ApiResponse::found(
                    client.releases(name.owner(), name.name()).await?,
                    format!("GitHub repository `{repository}`"),
                )
            }
            Self::Release { repository, tag } => {
                let name: RepositoryName = repository.parse()?;
                let found = match &tag {
                    Some(tag) => {
                        client
                            .release_by_tag(name.owner(), name.name(), tag)
                            .await?
                    }
                    None => client.latest_release(name.owner(), name.name()).await?,
                };
                let tag = tag.as_deref().unwrap_or("latest");
                ApiResponse::found(found, format!("GitHub release `{repository} {tag}`"))
            }
        }
    }
}
