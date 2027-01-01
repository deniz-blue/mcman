use std::path::Path;

use mcman_edit::PackHeader;
use mcman_model::addons::{download::DownloadAddon, AddonKind, AddonSource};

pub const ADDABLE_KINDS: [AddonKind; 13] = [
    AddonKind::Modrinth,
    AddonKind::CurseForge,
    AddonKind::Hangar,
    AddonKind::Spigot,
    AddonKind::GitHub,
    AddonKind::Maven,
    AddonKind::Download,
    AddonKind::File,
    AddonKind::Folder,
    AddonKind::PaperMc,
    AddonKind::Fabric,
    AddonKind::NeoForge,
    AddonKind::Forge,
];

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

pub fn kind_label(kind: AddonKind) -> &'static str {
    match kind {
        AddonKind::Download => "download",
        AddonKind::File => "use file",
        AddonKind::Folder => "use folder",
        kind => kind.source_name(),
    }
}

pub fn addable_kind(type_name: &str) -> Option<AddonKind> {
    ADDABLE_KINDS
        .into_iter()
        .find(|kind| kind.type_name() == type_name)
}

pub fn kind_named_in(text: &str, root: &Path, offered: &[AddonKind]) -> Option<AddonKind> {
    let text = text.trim();
    let is_path = ["./", "../", "/", "~/"]
        .iter()
        .any(|start| text.starts_with(start));
    if is_path {
        return Some(if root.join(text).is_dir() {
            AddonKind::Folder
        } else {
            AddonKind::File
        });
    }

    let kind = text.parse::<AddonSource>().ok()?.kind();
    if offered.contains(&kind) || !AddonSource::is_on_a_file_host(text) {
        return Some(kind);
    }

    DownloadAddon::at(text).map(|_| AddonKind::Download)
}

pub fn kinds_offered(header: &PackHeader, holds_only_downloads: bool) -> Vec<AddonKind> {
    let has = |names: &[&str]| {
        header
            .loaders
            .iter()
            .any(|loader| names.contains(&loader.as_str()))
    };
    let serves_plugins = has(&PROXIES_AND_PLUGIN_SERVERS);
    let unmodded = header.loaders.is_empty();

    ADDABLE_KINDS
        .into_iter()
        .filter(|kind| match kind {
            AddonKind::Hangar | AddonKind::Spigot => serves_plugins,
            AddonKind::File | AddonKind::Folder => !holds_only_downloads,
            AddonKind::PaperMc => !holds_only_downloads && (serves_plugins || unmodded),
            AddonKind::Fabric => !holds_only_downloads && (has(&["fabric"]) || unmodded),
            AddonKind::NeoForge => !holds_only_downloads && (has(&["neoforge"]) || unmodded),
            AddonKind::Forge => !holds_only_downloads && (has(&["forge"]) || unmodded),
            _ => true,
        })
        .collect()
}
