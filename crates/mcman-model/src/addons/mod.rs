use std::{
    fmt,
    path::{Path, PathBuf},
};

use kdl::KdlNode;
use mcman_kdl::{
    kdl_variants, write_entries, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite,
    Reader, ValueKind,
};

use crate::addons::version_request::VersionRequest;

const ADDON_TYPE: EntryDescription =
    EntryDescription::new("source", ValueKind::Variant, "where it comes from");

pub mod buildtools;
pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod file;
pub mod folder;
pub mod forge;
pub mod git;
pub mod github;
pub mod hangar;
pub mod install;
pub mod jenkins;
pub mod maven;
mod meta;
pub mod modrinth;
pub mod neoforge;
pub mod papermc;
pub mod spigot;
pub mod version_request;

fn source_path(written: String) -> PathBuf {
    match written.is_empty() {
        true => PathBuf::new(),
        false => path_clean::clean(written),
    }
}

pub use meta::{AddonMeta, OptionalInstall, PackageMeta};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addon {
    pub source: AddonSource,
    pub meta: AddonMeta,
}

impl KdlMaybeRead for Addon {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let source = AddonSource::read_with(reader);
        let meta = AddonMeta::read(reader);

        Some(Self {
            source: source?,
            meta,
        })
    }
}

impl KdlNamedNode for Addon {
    const NODE_NAME: &'static str = "use";
    const MEANING: &'static str =
        "An addon such as a mod, plugin, resource pack, data pack, config file, or anything else";
}

impl KdlNamedNode for AddonSource {
    const NODE_NAME: &'static str = Addon::NODE_NAME;
    const MEANING: &'static str = "adds what the package is made from";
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
    AddonSource(AddonKind) reads ADDON_TYPE {
        Modrinth => modrinth::ModrinthAddon,
        PaperMc => papermc::PaperMcAddon,
        Fabric => fabric::FabricAddon,
        NeoForge => neoforge::NeoForgeAddon,
        Forge => forge::ForgeAddon,
        Hangar => hangar::HangarAddon,
        Spigot => spigot::SpigotAddon,
        CurseForge => curseforge::CurseForgeAddon,
        GitHub => github::GitHubAddon,
        Maven => maven::MavenAddon,
        Download => download::DownloadAddon,
        Jenkins => jenkins::JenkinsAddon,
        BuildTools => buildtools::BuildToolsAddon,
        File => file::FileAddon,
        Folder => folder::FolderAddon,
        Git => git::GitAddon,
    }
}

impl AddonKind {
    pub const fn source_name(self) -> &'static str {
        match self {
            Self::Modrinth => "Modrinth",
            Self::CurseForge => "CurseForge",
            Self::Hangar => "Hangar",
            Self::Spigot => "SpigotMC",
            Self::GitHub => "GitHub",
            Self::Maven => "Maven",
            Self::Jenkins => "Jenkins",
            Self::PaperMc => "PaperMC",
            Self::Fabric => "Fabric",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
            Self::BuildTools => "BuildTools",
            Self::Git => "Git",
            Self::Download => "URL",
            Self::File => "file",
            Self::Folder => "folder",
        }
    }
}

impl AddonSource {
    pub fn is_pinned_by_lockfile(&self) -> bool {
        !matches!(self, Self::File(_) | Self::Folder(_))
    }

    pub fn name(&self) -> String {
        match self {
            Self::Modrinth(addon) => addon.id.clone(),
            Self::PaperMc(addon) => addon.project.clone(),
            Self::Hangar(addon) => addon.project.clone(),
            Self::Spigot(addon) => addon.resource.clone(),
            Self::CurseForge(addon) => addon.project.clone(),
            Self::GitHub(addon) => addon.repository.clone(),
            Self::Maven(addon) => format!("{}:{}", addon.group, addon.artifact),
            Self::Jenkins(addon) => addon.job.clone(),
            Self::Download(addon) => addon.url.clone(),
            Self::Git(addon) => addon.url.clone(),
            Self::File(addon) => addon.from.display().to_string(),
            Self::Folder(addon) => addon.from.display().to_string(),
            Self::Fabric(addon) => addon.install.name().to_owned(),
            Self::NeoForge(addon) => addon.install.name().to_owned(),
            Self::Forge(addon) => addon.install.name().to_owned(),
            Self::BuildTools(_) => self.type_name().to_owned(),
        }
    }

    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Modrinth(addon) => addon.version.as_deref(),
            Self::PaperMc(addon) => addon.build.as_deref(),
            Self::Fabric(addon) => addon.loader.as_deref(),
            Self::NeoForge(addon) => addon.version.as_deref(),
            Self::Forge(addon) => addon.version.as_deref(),
            Self::Hangar(addon) => addon.version.as_deref(),
            Self::Spigot(addon) => addon.version.as_deref(),
            Self::CurseForge(addon) => addon.version.as_deref(),
            Self::GitHub(addon) => addon.tag.as_deref(),
            Self::Maven(addon) => addon.version.as_deref(),
            Self::Jenkins(addon) => addon.build.as_deref(),
            Self::BuildTools(addon) => addon.build.as_deref(),
            Self::Git(addon) => addon.rev.as_deref(),
            Self::Download(_) | Self::File(_) | Self::Folder(_) => None,
        }
    }

    pub fn version_entry(&self) -> Option<&'static EntryDescription> {
        match self {
            Self::Modrinth(_) => Some(&modrinth::VERSION),
            Self::PaperMc(_) => Some(&papermc::BUILD),
            Self::Fabric(_) => Some(&fabric::LOADER),
            Self::NeoForge(_) => Some(&neoforge::VERSION),
            Self::Forge(_) => Some(&forge::VERSION),
            Self::Hangar(_) => Some(&hangar::VERSION),
            Self::Spigot(_) => Some(&spigot::VERSION),
            Self::CurseForge(_) => Some(&curseforge::VERSION),
            Self::GitHub(_) => Some(&github::TAG),
            Self::Maven(_) => Some(&maven::VERSION),
            Self::Jenkins(_) => Some(&jenkins::BUILD),
            Self::BuildTools(_) => Some(&buildtools::BUILD),
            Self::Git(_) => Some(&git::REV),
            Self::Download(_) | Self::File(_) | Self::Folder(_) => None,
        }
    }

    pub fn follows_latest(&self) -> bool {
        match self {
            Self::Git(addon) => addon.rev.is_none(),
            _ => {
                self.version_entry().is_some()
                    && VersionRequest::of(self.version()).exact().is_none()
            }
        }
    }

    pub fn local_path(&self) -> Option<&Path> {
        match self {
            Self::File(addon) => Some(&addon.from),
            Self::Folder(addon) => Some(&addon.from),
            _ => None,
        }
    }
}
