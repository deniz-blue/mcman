use clap::Subcommand;
use mcman_api::curseforge::{CurseForgeClass, CurseForgeClient};
use mcman_resolve::{addon::curseforge::find_project, error::ProviderError};
use mcman_types::ModLoader;
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::{cli::api::ApiResponse, config::Config};

#[derive(Debug, Subcommand)]
pub enum CurseForgeCommand {
    /// CurseForge project
    Project {
        /// Project slug or ID
        project: String,
    },
    /// Files of a CurseForge project, latest first
    Files {
        /// Project slug or ID
        project: String,
        /// Restrict to a mod loader
        #[arg(long)]
        loader: Option<ModLoader>,
        /// Restrict to a Minecraft version
        #[arg(long, value_name = "VERSION")]
        game_version: Option<String>,
    },
    /// CurseForge file
    File {
        /// Project slug or ID
        project: String,
        /// File ID
        file: u64,
    },
}

impl CurseForgeCommand {
    fn project(&self) -> &str {
        match self {
            Self::Project { project }
            | Self::Files { project, .. }
            | Self::File { project, .. } => project,
        }
    }

    pub async fn fetch(self, http: ClientWithMiddleware) -> Result<ApiResponse> {
        let key =
            Config::load()?
                .curseforge_api_key
                .ok_or_else(|| ProviderError::NoCurseForgeKey {
                    name: self.project().to_owned(),
                })?;
        let client = CurseForgeClient::new(http, key);
        let asked = self.project().to_owned();
        let project = find_project(&client, &asked, CurseForgeClass::Mods)
            .await?
            .id;

        match self {
            Self::Project { .. } => ApiResponse::found(
                client.mod_by_id(project).await?,
                format!("CurseForge project `{asked}`"),
            ),
            Self::Files {
                loader,
                game_version,
                ..
            } => {
                let found = client
                    .latest_files(project, game_version.as_deref(), loader)
                    .await?;
                ApiResponse::json(&found)
            }
            Self::File { file, .. } => ApiResponse::found(
                client.file(project, file).await?,
                format!("CurseForge file `{asked} {file}`"),
            ),
        }
    }
}
