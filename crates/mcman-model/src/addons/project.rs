use mcman_io::relative_path::RelativePath;

use crate::addons::{
    buildtools::BuildToolsAddon, curseforge::CurseForgeAddon, download::DownloadAddon,
    fabric::FabricAddon, file::FileAddon, forge::ForgeAddon, git::GitAddon, github::GitHubAddon,
    hangar::HangarAddon, jenkins::JenkinsAddon, maven::MavenAddon, modrinth::ModrinthAddon,
    neoforge::NeoForgeAddon, papermc::PaperMcAddon, spigot::SpigotAddon, AddonSource,
};

impl AddonSource {
    pub fn project_only(&self) -> Self {
        match self {
            Self::Modrinth(addon) => Self::Modrinth(ModrinthAddon::new(addon.id.clone(), None)),
            Self::PaperMc(addon) => Self::PaperMc(PaperMcAddon {
                version: None,
                build: None,
                channel: None,
                ..addon.clone()
            }),
            Self::Fabric(addon) => Self::Fabric(FabricAddon {
                loader: None,
                installer: None,
                ..addon.clone()
            }),
            Self::NeoForge(addon) => Self::NeoForge(NeoForgeAddon {
                version: None,
                ..addon.clone()
            }),
            Self::Forge(addon) => Self::Forge(ForgeAddon {
                version: None,
                ..addon.clone()
            }),
            Self::Hangar(addon) => Self::Hangar(HangarAddon {
                version: None,
                ..addon.clone()
            }),
            Self::Spigot(addon) => Self::Spigot(SpigotAddon {
                version: None,
                ..addon.clone()
            }),
            Self::CurseForge(addon) => Self::CurseForge(CurseForgeAddon {
                version: None,
                channel: None,
                ..addon.clone()
            }),
            Self::GitHub(addon) => Self::GitHub(GitHubAddon {
                tag: None,
                asset: None,
                ..addon.clone()
            }),
            Self::Maven(addon) => Self::Maven(MavenAddon {
                version: None,
                classifier: None,
                extension: None,
                ..addon.clone()
            }),
            Self::Download(addon) => Self::Download(DownloadAddon {
                path: RelativePath::default(),
                checksums: None,
                size: None,
                ..addon.clone()
            }),
            Self::Jenkins(addon) => Self::Jenkins(JenkinsAddon {
                build: None,
                artifact: None,
                ..addon.clone()
            }),
            Self::BuildTools(addon) => Self::BuildTools(BuildToolsAddon {
                version: None,
                build: None,
                ..addon.clone()
            }),
            Self::File(addon) => Self::File(FileAddon {
                path: RelativePath::default(),
                url: None,
                ..addon.clone()
            }),
            Self::Folder(_) => self.clone(),
            Self::Git(addon) => Self::Git(GitAddon {
                path: RelativePath::default(),
                rev: None,
                ..addon.clone()
            }),
        }
    }
}
