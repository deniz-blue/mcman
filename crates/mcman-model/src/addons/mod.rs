use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{kdl_variants, write_entries, KdlMaybeRead, KdlRead, KdlWrite, Reader};

pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod file;
pub mod folder;
pub mod git;
pub mod github;
pub mod hangar;
pub mod jenkins;
pub mod maven;
mod meta;
pub mod modrinth;
pub mod papermc;
pub mod spigot;
pub mod version_request;

pub use meta::{AddonMeta, PackageMeta};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addon {
    pub source: AddonSource,
    pub meta: AddonMeta,
}

impl KdlMaybeRead for Addon {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        Some(Self {
            source: AddonSource::read_with(reader)?,
            meta: AddonMeta::read(reader),
        })
    }
}

impl KdlWrite for Addon {
    fn write(&self, node: &mut KdlNode) {
        self.source.write(node);
        self.meta.write(node);
    }
}

impl fmt::Display for Addon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}

kdl_variants! {
    AddonSource reads "addon type" {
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
        File => file::FileAddon,
        Folder => folder::FolderAddon,
        Git => git::GitAddon,
    }
}

impl AddonSource {
    pub fn is_pinned_by_lockfile(&self) -> bool {
        !matches!(self, Self::File(_) | Self::Folder(_))
    }
}
