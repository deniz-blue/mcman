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
    /// Modrinth project
    Project {
        /// Project slug or ID
        project: String,
    },
    /// Versions of a Modrinth project, latest first
    Versions {
        /// Project slug or ID
        project: String,
        /// Restrict to a loader, repeatable
        #[arg(long = "loader", value_name = "LOADER")]
        loaders: Vec<String>,
        /// Restrict to a Minecraft version, repeatable
        #[arg(long = "game-version", value_name = "VERSION")]
        game_versions: Vec<String>,
        /// Restrict to featured (`true`) or not featured (`false`) versions
        #[arg(long, hide_possible_values = true)]
        featured: Option<bool>,
    },
    /// Modrinth version
    Version {
        /// Version id
        version: String,
    },
    /// Modrinth version of a file
    VersionOfFile {
        /// SHA-1 or SHA-512 hash of the file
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
