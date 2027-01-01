use std::{
    fmt,
    path::{Path, PathBuf},
};

use kdl::KdlNode;
use mcman_kdl::{
    kdl_variants, write_entries, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite,
    Reader, ValueKind,
};
use mcman_types::Side;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::addons::{channel::Channel, version_request::VersionRequest};
use crate::version::exact_version;

pub(crate) const ADDON_TYPE: EntryDescription =
    EntryDescription::new("source", ValueKind::Variant, "where it comes from");

#[macro_use]
mod declare;
pub mod buildtools;
pub mod channel;
pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod file;
mod filename;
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
mod project;
pub mod spigot;
pub mod version_request;
mod web_address;

fn source_path(written: String) -> PathBuf {
    if written.is_empty() {
        PathBuf::new()
    } else {
        path_clean::clean(written)
    }
}

pub use web_address::NotAnAddonAddress;

pub use meta::{AddonMeta, OptionalInstall};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addon {
    pub source: AddonSource,
    pub meta: AddonMeta,
}

impl AddonSource {
    pub(crate) fn read_to_install(reader: &mut Reader) -> Option<Self> {
        let source = Self::read_with(reader)?;
        match &source {
            Self::Download(download) if download.path.is_root() => reader
                .reject("`download` needs a `filename` when its url has no file name".to_owned()),
            Self::File(file) if file.path.is_root() && !file.from.as_os_str().is_empty() => {
                reader.reject(
                    "`file` needs a `filename` when its source has no file name".to_owned(),
                );
            }
            Self::Download(_)
            | Self::File(_)
            | Self::Modrinth(_)
            | Self::PaperMc(_)
            | Self::Fabric(_)
            | Self::NeoForge(_)
            | Self::Forge(_)
            | Self::Hangar(_)
            | Self::Spigot(_)
            | Self::CurseForge(_)
            | Self::GitHub(_)
            | Self::Maven(_)
            | Self::Jenkins(_)
            | Self::BuildTools(_)
            | Self::Folder(_)
            | Self::Git(_) => {}
        }

        Some(source)
    }
}

impl KdlMaybeRead for Addon {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let source = AddonSource::read_to_install(reader);
        if matches!(source, Some(AddonSource::File(_))) {
            reader.renamed_property("url", AddonMeta::DOWNLOAD_URL_PROPERTY);
        }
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
    #[derive(Hash, Serialize, Deserialize)]
    #[serde(tag = "type", rename_all = "lowercase")]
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

#[macro_export]
macro_rules! match_addon_source {
    ($source:expr, $addon:ident => $body:expr) => {
        match $source {
            $crate::addons::AddonSource::Modrinth($addon) => $body,
            $crate::addons::AddonSource::PaperMc($addon) => $body,
            $crate::addons::AddonSource::Fabric($addon) => $body,
            $crate::addons::AddonSource::NeoForge($addon) => $body,
            $crate::addons::AddonSource::Forge($addon) => $body,
            $crate::addons::AddonSource::Hangar($addon) => $body,
            $crate::addons::AddonSource::Spigot($addon) => $body,
            $crate::addons::AddonSource::CurseForge($addon) => $body,
            $crate::addons::AddonSource::GitHub($addon) => $body,
            $crate::addons::AddonSource::Maven($addon) => $body,
            $crate::addons::AddonSource::Download($addon) => $body,
            $crate::addons::AddonSource::Jenkins($addon) => $body,
            $crate::addons::AddonSource::BuildTools($addon) => $body,
            $crate::addons::AddonSource::File($addon) => $body,
            $crate::addons::AddonSource::Folder($addon) => $body,
            $crate::addons::AddonSource::Git($addon) => $body,
        }
    };
}

impl AddonKind {
    pub fn runs_only_on(self) -> Option<Side> {
        (self == Self::PaperMc).then_some(Side::Server)
    }

    pub const fn gives_modpacks(self) -> bool {
        match self {
            Self::Modrinth
            | Self::CurseForge
            | Self::GitHub
            | Self::Maven
            | Self::Jenkins
            | Self::Download
            | Self::File
            | Self::Folder
            | Self::Git => true,
            Self::Hangar
            | Self::Spigot
            | Self::PaperMc
            | Self::Fabric
            | Self::NeoForge
            | Self::Forge
            | Self::BuildTools => false,
        }
    }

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
            Self::GitHub(addon) => addon.repository.to_string(),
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

    pub fn page(&self) -> Option<Url> {
        match self {
            Self::Modrinth(addon) => addon.page(),
            Self::GitHub(addon) => addon.page(),
            Self::Spigot(addon) => addon.page(),
            Self::Maven(addon) => addon.page(),
            Self::Jenkins(addon) => addon.page(),
            Self::PaperMc(addon) => addon.page(),
            Self::Git(addon) => addon.page(),
            _ => None,
        }
    }

    pub fn version_page(&self) -> Option<Url> {
        match self {
            Self::Modrinth(addon) => addon.version_page(),
            Self::GitHub(addon) => addon.version_page(),
            Self::Maven(addon) => addon.version_page(),
            Self::Jenkins(addon) => addon.version_page(),
            _ => None,
        }
    }

    pub fn version(&self) -> Option<&str> {
        self.version_property()?.1
    }

    pub fn channel(&self) -> Option<Channel> {
        match self {
            Self::Modrinth(addon) => addon.channel,
            Self::CurseForge(addon) => addon.channel,
            Self::PaperMc(addon) => addon.channel,
            _ => None,
        }
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version(), self.channel())
    }

    pub fn version_entry(&self) -> Option<&'static EntryDescription> {
        Some(self.version_property()?.0)
    }

    fn version_property(&self) -> Option<(&'static EntryDescription, Option<&str>)> {
        let (entry, written) = match self {
            Self::Modrinth(addon) => (&modrinth::VERSION, &addon.version),
            Self::PaperMc(addon) => (&papermc::BUILD, &addon.build),
            Self::Fabric(addon) => (&fabric::LOADER, &addon.loader),
            Self::NeoForge(addon) => (&neoforge::VERSION, &addon.version),
            Self::Forge(addon) => (&forge::VERSION, &addon.version),
            Self::Hangar(addon) => (&hangar::VERSION, &addon.version),
            Self::Spigot(addon) => (&spigot::VERSION, &addon.version),
            Self::CurseForge(addon) => (&curseforge::VERSION, &addon.version),
            Self::GitHub(addon) => (&github::TAG, &addon.tag),
            Self::Maven(addon) => (&maven::VERSION, &addon.version),
            Self::Jenkins(addon) => (&jenkins::BUILD, &addon.build),
            Self::BuildTools(addon) => (&buildtools::BUILD, &addon.build),
            Self::Git(addon) => (&git::REV, &addon.rev),
            Self::Download(_) | Self::File(_) | Self::Folder(_) => return None,
        };

        Some((entry, written.as_deref()))
    }

    pub fn follows_latest(&self) -> bool {
        match self {
            Self::Git(addon) => addon.rev.is_none(),
            _ => self.version_entry().is_some() && exact_version(self.version()).is_none(),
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
