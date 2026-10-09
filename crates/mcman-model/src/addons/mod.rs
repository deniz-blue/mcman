use mcman_kdl::kdl_variants;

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
    Addon reads "addon type" {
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
