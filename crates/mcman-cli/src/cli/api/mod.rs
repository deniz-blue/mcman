use clap::{Args, Subcommand};
use mcman_io::{http::create_base_http_client, request_limit::RequestLimit};
use mcman_resolve::context::REQUESTS_IN_FLIGHT;
use miette::{Diagnostic, IntoDiagnostic, Result};
use serde::Serialize;
use serde_json::Value;
use thiserror::Error;

use crate::cli::stdout::print_stdout;

mod buildtools;
mod curseforge;
mod fabric;
mod forge;
mod github;
mod hangar;
mod jenkins;
mod maven;
mod modrinth;
mod mojang;
mod neoforge;
mod papermc;
mod quilt;
mod spigot;

use buildtools::BuildToolsCommand;
use curseforge::CurseForgeCommand;
use fabric::FabricCommand;
use forge::ForgeCommand;
use github::GitHubCommand;
use hangar::HangarCommand;
use jenkins::JenkinsCommand;
use maven::MavenCommand;
use modrinth::ModrinthCommand;
use mojang::MojangCommand;
use neoforge::NeoForgeCommand;
use papermc::PaperMcCommand;
use quilt::QuiltCommand;
use spigot::SpigotCommand;

#[derive(Debug, Args)]
pub struct ApiArgs {
    #[command(subcommand)]
    pub service: ApiService,
}

#[derive(Debug, Subcommand)]
pub enum ApiService {
    /// Modrinth (api.modrinth.com)
    #[command(subcommand)]
    Modrinth(ModrinthCommand),
    /// CurseForge, which needs an API key (api.curseforge.com)
    #[command(subcommand, name = "curseforge")]
    CurseForge(CurseForgeCommand),
    /// Hangar (hangar.papermc.io)
    #[command(subcommand)]
    Hangar(HangarCommand),
    /// SpigotMC resources through Spiget (api.spiget.org)
    #[command(subcommand)]
    Spigot(SpigotCommand),
    /// GitHub repositories and releases (api.github.com)
    #[command(subcommand, name = "github")]
    GitHub(GitHubCommand),
    /// PaperMC's downloads (fill.papermc.io)
    #[command(subcommand, name = "papermc")]
    PaperMc(PaperMcCommand),
    /// Mojang's version manifest (piston-meta.mojang.com)
    #[command(subcommand)]
    Mojang(MojangCommand),
    /// Fabric meta (meta.fabricmc.net)
    #[command(subcommand)]
    Fabric(FabricCommand),
    /// Quilt meta (meta.quiltmc.org)
    #[command(subcommand)]
    Quilt(QuiltCommand),
    /// Forge's file server (files.minecraftforge.net)
    #[command(subcommand)]
    Forge(ForgeCommand),
    /// NeoForge's Maven repository (maven.neoforged.net)
    #[command(subcommand, name = "neoforge")]
    NeoForge(NeoForgeCommand),
    /// Any Maven repository
    #[command(subcommand)]
    Maven(MavenCommand),
    /// Any Jenkins server
    #[command(subcommand)]
    Jenkins(JenkinsCommand),
    /// Spigot's BuildTools version info (hub.spigotmc.org)
    #[command(subcommand, name = "buildtools")]
    BuildTools(BuildToolsCommand),
}

pub enum ApiResponse {
    Json(Value),
    Xml(String),
}

impl ApiResponse {
    fn json(response: &impl Serialize) -> Result<Self> {
        Ok(Self::Json(
            serde_json::to_value(response).into_diagnostic()?,
        ))
    }

    fn found(found: Option<impl Serialize>, wanted: String) -> Result<Self> {
        Self::json(&found.ok_or(NotFound(wanted))?)
    }
}

#[derive(Debug, Error, Diagnostic)]
#[error("{0} was not found")]
#[diagnostic(code(mcman::api_not_found))]
struct NotFound(String);

impl ApiArgs {
    pub async fn run(self) -> Result<()> {
        let http = create_base_http_client(RequestLimit::new(REQUESTS_IN_FLIGHT));
        let response = match self.service {
            ApiService::Modrinth(command) => command.fetch(http).await?,
            ApiService::CurseForge(command) => command.fetch(http).await?,
            ApiService::Hangar(command) => command.fetch(http).await?,
            ApiService::Spigot(command) => command.fetch(http).await?,
            ApiService::GitHub(command) => command.fetch(http).await?,
            ApiService::PaperMc(command) => command.fetch(http).await?,
            ApiService::Mojang(command) => command.fetch(http).await?,
            ApiService::Fabric(command) => command.fetch(http).await?,
            ApiService::Quilt(command) => command.fetch(http).await?,
            ApiService::Forge(command) => command.fetch(http).await?,
            ApiService::NeoForge(command) => command.fetch(http).await?,
            ApiService::Maven(command) => command.fetch(http).await?,
            ApiService::Jenkins(command) => command.fetch(http).await?,
            ApiService::BuildTools(command) => command.fetch(http).await?,
        };

        match response {
            ApiResponse::Json(value) => {
                let json =
                    serde_json::to_string_pretty(&value).expect("a JSON value always serializes");
                print_stdout(&format!("{json}\n"))
            }
            ApiResponse::Xml(xml) => print_stdout(&xml),
        }
    }
}
