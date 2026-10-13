use clap::Subcommand;
use mcman_api::modrinth::{
    ModrinthClient, ModrinthHashAlgorithm, ModrinthProjectId, ModrinthVersionId,
    ModrinthVersionQuery,
};
use miette::{miette, Result};
use reqwest_middleware::ClientWithMiddleware;

use crate::cli::api::{ApiResponse, NotFound};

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
    /// The version a file belongs to
    VersionOfFile {
        /// The file's sha1 or sha512, in hex
        hash: String,
    },
}

impl ModrinthCommand {
    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let client = ModrinthClient::new(http);

        match self {
            Self::Project { project } => {
                let found = client.project(&ModrinthProjectId(project.clone())).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("Modrinth project `{project}`")))?;
                ApiResponse::json(&found)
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
                let found =
                    found.ok_or_else(|| NotFound(format!("Modrinth project `{project}`")))?;
                ApiResponse::json(&found)
            }
            Self::Version { version } => {
                let found = client.version(&ModrinthVersionId(version.clone())).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("Modrinth version `{version}`")))?;
                ApiResponse::json(&found)
            }
            Self::VersionOfFile { hash } => {
                let algorithm = ModrinthHashAlgorithm::of_hex_digest(&hash)
                    .ok_or_else(|| miette!("`{hash}` is neither a sha1 nor a sha512"))?;
                let found = client.version_of_file(&hash, algorithm).await?;
                let found = found.ok_or_else(|| {
                    NotFound(format!("Modrinth file with {} `{hash}`", algorithm.name()))
                })?;
                ApiResponse::json(&found)
            }
        }
    }
}
