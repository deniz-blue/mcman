use clap::{Subcommand, ValueEnum};
use mcman_api::curseforge::{mod_loader_type, CurseForgeClient};
use mcman_ops::resolve::{addon::curseforge::find_project, ProviderError};
use miette::Result;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    cli::api::{ApiResponse, NotFound},
    config::Config,
};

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
        loader: Option<Loader>,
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

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Loader {
    Fabric,
    Forge,
    #[value(name = "neoforge")]
    NeoForge,
    Quilt,
}

impl Loader {
    fn name(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
            Self::Quilt => "quilt",
        }
    }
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
        let project = find_project(&client, &asked).await?.id;
        let missing = || NotFound(format!("CurseForge project `{asked}`"));

        match self {
            Self::Project { .. } => {
                let found = client.mod_by_id(project).await?.ok_or_else(missing)?;
                ApiResponse::json(&found)
            }
            Self::Files {
                loader,
                game_version,
                ..
            } => {
                let loader = loader.and_then(|loader| mod_loader_type(loader.name()));
                let found = client
                    .latest_files(project, game_version.as_deref(), loader)
                    .await?;
                ApiResponse::json(&found)
            }
            Self::File { file, .. } => {
                let found = client.file(project, file).await?;
                let found =
                    found.ok_or_else(|| NotFound(format!("CurseForge file `{asked} {file}`")))?;
                ApiResponse::json(&found)
            }
        }
    }
}
