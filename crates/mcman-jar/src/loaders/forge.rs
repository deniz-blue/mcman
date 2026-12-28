use std::collections::BTreeMap;

use mcman_types::Side;
use serde::Deserialize;
use serde_with::{serde_as, DefaultOnError, DisplayFromStr, PickFirst};

use super::{declared_mod, Loader};
use crate::{DeclaredMod, Dependency, DependencyKind, VersionRange};

const JAR_VERSION: &str = "${file.jarVersion}";

#[serde_as]
#[derive(Deserialize)]
pub struct ModsToml {
    #[serde(default, rename = "clientSideOnly")]
    client_side_only: bool,
    #[serde(default)]
    mods: Vec<ModEntry>,
    #[serde_as(as = "DefaultOnError<BTreeMap<_, DefaultOnError>>")]
    #[serde(default)]
    dependencies: BTreeMap<String, Vec<DependencyEntry>>,
}

#[serde_as]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModEntry {
    mod_id: String,
    version: Option<String>,
    #[serde_as(as = "DefaultOnError")]
    #[serde(default)]
    display_name: Option<String>,
}

#[serde_as]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DependencyEntry {
    mod_id: String,
    r#type: Option<ForgeDependencyType>,
    #[serde_as(as = "Option<PickFirst<(_, DisplayFromStr)>>")]
    #[serde(default)]
    mandatory: Option<bool>,
    version_range: Option<String>,
    side: Option<ForgeSide>,
}

// Forge reads `type` and `side` without regard to case.
#[derive(Deserialize)]
#[serde(from = "String")]
enum ForgeDependencyType {
    Required,
    Optional,
    Discouraged,
    Incompatible,
}

impl From<String> for ForgeDependencyType {
    fn from(written: String) -> Self {
        match written.to_ascii_lowercase().as_str() {
            "optional" => Self::Optional,
            "discouraged" => Self::Discouraged,
            "incompatible" => Self::Incompatible,
            _ => Self::Required,
        }
    }
}

impl From<ForgeDependencyType> for DependencyKind {
    fn from(written: ForgeDependencyType) -> Self {
        match written {
            ForgeDependencyType::Required => Self::Required,
            ForgeDependencyType::Optional => Self::Optional,
            ForgeDependencyType::Discouraged => Self::Discouraged,
            ForgeDependencyType::Incompatible => Self::Incompatible,
        }
    }
}

#[derive(Deserialize)]
#[serde(from = "String")]
enum ForgeSide {
    Client,
    Server,
    Both,
}

impl From<String> for ForgeSide {
    fn from(written: String) -> Self {
        match written.to_ascii_lowercase().as_str() {
            "client" => Self::Client,
            "server" => Self::Server,
            _ => Self::Both,
        }
    }
}

impl From<ForgeSide> for Side {
    fn from(written: ForgeSide) -> Self {
        match written {
            ForgeSide::Client => Self::Client,
            ForgeSide::Server => Self::Server,
            ForgeSide::Both => Self::Both,
        }
    }
}

impl ModsToml {
    /// NeoForge for Minecraft 1.20.4 and older reads the file of Forge.
    pub fn loader(&self) -> Loader {
        let mut needed = self.dependencies.values().flatten();
        if needed.any(|entry| entry.mod_id == "neoforge") {
            Loader::NeoForge
        } else {
            Loader::Forge
        }
    }

    pub fn mods(mut self, loader: Loader, jar_version: Option<&str>) -> Vec<DeclaredMod> {
        let mods = self.mods.into_iter().map(|entry| {
            let needed = self.dependencies.remove(&entry.mod_id).unwrap_or_default();
            let version = entry.version.and_then(|version| {
                if version.contains(JAR_VERSION) {
                    Some(version.replace(JAR_VERSION, jar_version?))
                } else {
                    Some(version)
                }
            });
            DeclaredMod {
                name: entry.display_name,
                version,
                dependencies: needed.into_iter().map(Dependency::from).collect(),
                runs_on: match self.client_side_only {
                    true => Side::Client,
                    false => Side::Both,
                },
                ..declared_mod(loader, entry.mod_id)
            }
        });

        mods.collect()
    }
}

impl From<DependencyEntry> for Dependency {
    fn from(entry: DependencyEntry) -> Self {
        let kind = entry.r#type.map_or_else(
            || DependencyKind::required_if(entry.mandatory.unwrap_or(true)),
            DependencyKind::from,
        );
        let range = entry.version_range.filter(|range| !range.trim().is_empty());
        let versions = range.map_or_else(VersionRange::every_version, VersionRange::Written);

        Self {
            side: entry.side.map_or(Side::Both, Side::from),
            ..Dependency::on(entry.mod_id, kind, versions)
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum McmodInfo {
    Listed(Vec<McmodEntry>),
    Wrapped {
        #[serde(rename = "modList")]
        mod_list: Vec<McmodEntry>,
    },
}

#[derive(Deserialize)]
pub struct McmodEntry {
    modid: String,
    name: Option<String>,
    version: Option<String>,
    #[serde(default, rename = "requiredMods")]
    required_mods: Vec<String>,
}

impl From<McmodInfo> for Vec<DeclaredMod> {
    fn from(file: McmodInfo) -> Self {
        let (McmodInfo::Listed(mods) | McmodInfo::Wrapped { mod_list: mods }) = file;

        mods.into_iter().map(DeclaredMod::from).collect()
    }
}

impl From<McmodEntry> for DeclaredMod {
    fn from(entry: McmodEntry) -> Self {
        let needed = entry.required_mods.into_iter().map(|needed| {
            let (id, versions) = match needed.split_once('@') {
                Some((id, range)) => (id.to_owned(), VersionRange::Written(range.to_owned())),
                None => (needed, VersionRange::every_version()),
            };
            Dependency::on(id, DependencyKind::Required, versions)
        });

        Self {
            name: entry.name,
            version: entry.version,
            dependencies: needed.collect(),
            ..declared_mod(Loader::Forge, entry.modid)
        }
    }
}
