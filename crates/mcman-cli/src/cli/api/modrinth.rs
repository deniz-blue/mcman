use clap::Subcommand;
use mcman_api::modrinth::{
    ModrinthClient, ModrinthProjectId, ModrinthVersionId, ModrinthVersionQuery,
};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::cli::api::NotFound;

#[derive(Debug, Subcommand)]
pub enum ModrinthCommand {
    /// A project
    Project {
        /// Project id or slug
        project: String,
    },
    /// A project's versions, newest first
    Versions {
        /// Project id or slug
        project: String,
        /// Only versions for this loader; repeatable
        #[arg(long = "loader", value_name = "LOADER")]
        loaders: Vec<String>,
        /// Only versions for this Minecraft version; repeatable
        #[arg(long = "game-version", value_name = "VERSION")]
        game_versions: Vec<String>,
        /// Only featured versions, or only the rest
        #[arg(long)]
        featured: Option<bool>,
    },
    /// A version
    Version {
        /// Version id
        version: String,
    },
}

impl ModrinthCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<Value> {
        let client = ModrinthClient::new(http);

        match self {
            Self::Project { project } => {
                let found = client.project(&ModrinthProjectId(project.clone())).await?;
                Ok(found.ok_or_else(|| NotFound(format!("Modrinth project `{project}`")))?)
            }
            Self::Versions {
                project,
                loaders,
                game_versions,
                featured,
            } => {
                let query = ModrinthVersionQuery {
                    loaders,
                    game_versions,
                    featured,
                };
                let found = client
                    .versions(&ModrinthProjectId(project.clone()), &query)
                    .await?;
                Ok(found.ok_or_else(|| NotFound(format!("Modrinth project `{project}`")))?)
            }
            Self::Version { version } => {
                let found = client.version(&ModrinthVersionId(version.clone())).await?;
                Ok(found.ok_or_else(|| NotFound(format!("Modrinth version `{version}`")))?)
            }
        }
    }
}
