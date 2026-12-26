use std::collections::BTreeMap;

use mcman_types::Side;
use serde::Deserialize;
use serde_with::{serde_as, DefaultOnError, DisplayFromStr, PickFirst};

use super::{dependency, Loader};
use crate::{DeclaredMod, Dependency, DependencyKind};

const JAR_VERSION: &str = "${file.jarVersion}";

#[serde_as]
#[derive(Deserialize)]
pub struct ModsToml {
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
    r#type: Option<String>,
    #[serde_as(as = "Option<PickFirst<(_, DisplayFromStr)>>")]
    #[serde(default)]
    mandatory: Option<bool>,
    version_range: Option<String>,
    side: Option<String>,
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
                loader,
                id: entry.mod_id,
                name: entry.display_name,
                version,
                provides: Vec::new(),
                dependencies: needed.into_iter().map(Dependency::from).collect(),
            }
        });

        mods.collect()
    }
}

impl From<DependencyEntry> for Dependency {
    fn from(entry: DependencyEntry) -> Self {
        let written = entry.r#type.map(|kind| kind.to_ascii_lowercase());
        let kind = match written.as_deref() {
            Some("optional") => DependencyKind::Optional,
            Some("discouraged") => DependencyKind::Discouraged,
            Some("incompatible") => DependencyKind::Incompatible,
            Some(_) => DependencyKind::Required,
            None => DependencyKind::required_if(entry.mandatory.unwrap_or(true)),
        };
        let side = entry.side.map(|side| side.to_ascii_lowercase());
        let ranges = entry.version_range.filter(|range| !range.is_empty());

        Self {
            side: match side.as_deref() {
                Some("client") => Side::Client,
                Some("server") => Side::Server,
                _ => Side::Both,
            },
            ..dependency(entry.mod_id, kind, ranges.into_iter().collect())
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
            let (id, ranges) = match needed.split_once('@') {
                Some((id, range)) => (id.to_owned(), vec![range.to_owned()]),
                None => (needed, Vec::new()),
            };
            dependency(id, DependencyKind::Required, ranges)
        });

        Self {
            loader: Loader::Forge,
            id: entry.modid,
            name: entry.name,
            version: entry.version,
            provides: Vec::new(),
            dependencies: needed.collect(),
        }
    }
}
