use std::fmt::Display;

use kdl::KdlNode;

use crate::core::kdl::{
    kdl_variants, write_entries, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader,
};

pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod github;
pub mod hangar;
pub mod jenkins;
pub mod maven;
pub mod modrinth;
pub mod papermc;
pub mod spigot;

kdl_variants! {
    Addon reads "addon type" writes "use" {
        Modrinth => modrinth::ModrinthAddon,
        PaperMc => papermc::PaperMcAddon,
        FabricLoader => fabric::FabricLoaderAddon,
        Hangar => hangar::HangarAddon,
        CurseForge => curseforge::CurseForgeAddon,
        GitHub => github::GitHubAddon,
        Maven => maven::MavenAddon,
        Download => download::DownloadAddon,
        Jenkins => jenkins::JenkinsAddon,
        Spigot => spigot::SpigotAddon,
    }
}

impl Addon {
    pub fn name(&self) -> String {
        match self {
            Self::Modrinth(addon) => addon.id.clone(),
            Self::PaperMc(addon) => addon.project.clone(),
            Self::Hangar(addon) => addon.project.clone(),
            Self::CurseForge(addon) => addon.project.clone(),
            Self::GitHub(addon) => addon.repository.clone(),
            Self::Maven(addon) => format!("{}:{}", addon.group, addon.artifact),
            Self::Download(addon) => addon.path.file_name().unwrap_or(&addon.url).to_owned(),
            Self::Jenkins(addon) => addon.job.clone(),
            Self::FabricLoader(_) | Self::Spigot(_) => self.type_name().to_owned(),
        }
    }
}
