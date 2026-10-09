use clap::{Args, Subcommand};
use mcman_io::http::create_base_http_client;
use miette::{Diagnostic, Result};
use serde_json::Value;
use thiserror::Error;

use crate::cli::stdout::print_stdout;

mod fabric;
mod forge;
mod jenkins;
mod maven;
mod modrinth;
mod mojang;
mod neoforge;
mod quilt;
mod spigot;

use fabric::FabricCommand;
use forge::ForgeCommand;
use jenkins::JenkinsCommand;
use maven::MavenCommand;
use modrinth::ModrinthCommand;
use mojang::MojangCommand;
use neoforge::NeoForgeCommand;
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
    #[command(subcommand)]
    Spigot(SpigotCommand),
}

pub enum ApiResponse {
    Json(Value),
    Xml(String),
}

#[derive(Debug, Error, Diagnostic)]
#[error("{0} was not found")]
#[diagnostic(code(mcman::api_not_found))]
struct NotFound(String);

impl ApiArgs {
    pub async fn run(self) -> Result<()> {
        let http = create_base_http_client();
        let response = match self.service {
            ApiService::Modrinth(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::Mojang(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::Fabric(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::Quilt(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::Forge(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::NeoForge(command) => command.fetch(http).await?,
            ApiService::Maven(command) => command.fetch(http).await?,
            ApiService::Jenkins(command) => ApiResponse::Json(command.fetch(http).await?),
            ApiService::Spigot(command) => ApiResponse::Json(command.fetch(http).await?),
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
