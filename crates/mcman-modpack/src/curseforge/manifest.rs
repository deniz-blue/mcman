use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MANIFEST_NAME: &str = "manifest.json";
pub const MANIFEST_VERSION: u32 = 1;
pub const OVERRIDES: &str = "overrides";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurseForgeManifestType {
    #[serde(rename = "minecraftModpack")]
    MinecraftModpack,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeManifest {
    pub minecraft: CurseForgeMinecraft,
    pub manifest_type: CurseForgeManifestType,
    pub manifest_version: u32,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub files: Vec<CurseForgeManifestFile>,
    #[serde(default = "default_overrides")]
    pub overrides: String,
}

impl CurseForgeManifest {
    pub fn loader_versions(&self) -> BTreeMap<String, String> {
        let loaders = self.minecraft.mod_loaders.iter();
        let loaders = loaders.filter_map(|loader| loader.id.split_once('-'));
        let minecraft = ("minecraft", self.minecraft.version.as_str());

        std::iter::once(minecraft)
            .chain(loaders)
            .map(|(name, version)| (name.to_owned(), version.to_owned()))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeMinecraft {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<CurseForgeModLoader>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurseForgeModLoader {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurseForgeManifestFile {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default)]
    pub required: bool,
}

fn default_overrides() -> String {
    OVERRIDES.to_owned()
}
