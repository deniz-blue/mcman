use mcman_edit::PackHeader;
use mcman_model::addons::{AddonKind, AddonSource};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::project_page::has_project_page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    #[default]
    Modrinth,
    CurseForge,
    Hangar,
    Spigot,
    GitHub,
    Maven,
    Url,
    File,
    Folder,
    PaperMc,
    Fabric,
    #[serde(rename = "neoforge")]
    NeoForge,
    Forge,
}

const PROXIES_AND_PLUGIN_SERVERS: [&str; 8] = [
    "paper",
    "purpur",
    "folia",
    "spigot",
    "bukkit",
    "velocity",
    "bungeecord",
    "waterfall",
];

impl SourceKind {
    pub const ALL: [SourceKind; 13] = [
        Self::Modrinth,
        Self::CurseForge,
        Self::Hangar,
        Self::Spigot,
        Self::GitHub,
        Self::Maven,
        Self::Url,
        Self::File,
        Self::Folder,
        Self::PaperMc,
        Self::Fabric,
        Self::NeoForge,
        Self::Forge,
    ];

    pub fn with_project_pages() -> impl Iterator<Item = SourceKind> {
        Self::ALL
            .into_iter()
            .filter(|source| has_project_page(*source))
    }

    pub fn named_in(text: &str, root: &Path) -> Option<SourceKind> {
        let text = text.trim();
        let is_path = ["./", "../", "/", "~/"]
            .iter()
            .any(|start| text.starts_with(start));
        if is_path {
            return Some(if root.join(text).is_dir() {
                Self::Folder
            } else {
                Self::File
            });
        }

        Self::of(text.parse::<AddonSource>().ok()?.kind())
    }

    pub fn of(kind: AddonKind) -> Option<SourceKind> {
        Self::ALL
            .into_iter()
            .find(|source| source.addon_kind() == kind)
    }

    pub fn addon_kind(self) -> AddonKind {
        match self {
            Self::Modrinth => AddonKind::Modrinth,
            Self::CurseForge => AddonKind::CurseForge,
            Self::Hangar => AddonKind::Hangar,
            Self::Spigot => AddonKind::Spigot,
            Self::GitHub => AddonKind::GitHub,
            Self::Maven => AddonKind::Maven,
            Self::Url => AddonKind::Download,
            Self::File => AddonKind::File,
            Self::Folder => AddonKind::Folder,
            Self::PaperMc => AddonKind::PaperMc,
            Self::Fabric => AddonKind::Fabric,
            Self::NeoForge => AddonKind::NeoForge,
            Self::Forge => AddonKind::Forge,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Url => "download",
            Self::File => "use file",
            Self::Folder => "use folder",
            source => source.addon_kind().source_name(),
        }
    }

    pub fn offered(header: &PackHeader, holds_only_downloads: bool) -> Vec<SourceKind> {
        let has = |names: &[&str]| {
            header
                .loaders
                .iter()
                .any(|loader| names.contains(&loader.as_str()))
        };
        let serves_plugins = has(&PROXIES_AND_PLUGIN_SERVERS);
        let unmodded = header.loaders.is_empty();

        Self::ALL
            .into_iter()
            .filter(|source| match source {
                Self::Hangar | Self::Spigot => serves_plugins,
                Self::File | Self::Folder => !holds_only_downloads,
                Self::PaperMc => !holds_only_downloads && (serves_plugins || unmodded),
                Self::Fabric => !holds_only_downloads && (has(&["fabric"]) || unmodded),
                Self::NeoForge => !holds_only_downloads && (has(&["neoforge"]) || unmodded),
                Self::Forge => !holds_only_downloads && (has(&["forge"]) || unmodded),
                _ => true,
            })
            .collect()
    }
}
