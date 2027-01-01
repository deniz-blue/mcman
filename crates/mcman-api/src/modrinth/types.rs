use std::fmt::Display;

use mcman_types::Side;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModrinthProjectId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModrinthVersionId(pub String);

impl ModrinthProjectId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for ModrinthProjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Display for ModrinthVersionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthProject {
    pub id: ModrinthProjectId,
    pub slug: String,
    #[serde(default)]
    pub project_type: Option<ModrinthProjectType>,
    pub title: String,
    pub description: String,
    pub client_side: ModrinthSideSupport,
    pub server_side: ModrinthSideSupport,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub versions: Vec<ModrinthVersionId>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthVersion {
    pub id: ModrinthVersionId,
    pub project_id: ModrinthProjectId,
    pub name: String,
    pub version_number: String,
    pub version_type: ModrinthVersionType,
    pub date_published: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<ModrinthFile>,
    pub dependencies: Vec<ModrinthDependency>,
    #[serde(default)]
    pub changelog: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: ModrinthFileHashes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthFileHashes {
    pub sha1: String,
    pub sha512: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthDependency {
    pub project_id: Option<ModrinthProjectId>,
    pub version_id: Option<ModrinthVersionId>,
    pub file_name: Option<String>,
    pub dependency_type: ModrinthDependencyType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum ModrinthProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
    DataPack,
    Plugin,
    #[serde(untagged)]
    #[strum(transparent)]
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModrinthVersionType {
    Release,
    Beta,
    Alpha,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModrinthDependencyType {
    Required,
    Optional,
    Incompatible,
    Embedded,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModrinthSideSupport {
    Required,
    Optional,
    Unsupported,
    #[serde(other)]
    Unknown,
}

impl ModrinthVersionType {
    fn rank(self) -> u8 {
        match self {
            Self::Release => 2,
            Self::Beta => 1,
            Self::Alpha | Self::Unknown => 0,
        }
    }

    pub fn is_at_least(self, floor: Self) -> bool {
        self.rank() >= floor.rank()
    }
}

impl ModrinthProject {
    pub fn side(&self) -> Option<Side> {
        use ModrinthSideSupport::{Optional, Required, Unknown, Unsupported};

        match (self.client_side, self.server_side) {
            (Unsupported, Unsupported) => None,
            (_, Unsupported) => Some(Side::Client),
            (Unsupported, _) => Some(Side::Server),
            (Required | Optional, Required | Optional) => Some(Side::Both),
            (Unknown, _) | (_, Unknown) => None,
        }
    }
}

impl ModrinthVersion {
    pub fn primary_file(&self) -> Option<&ModrinthFile> {
        self.files
            .iter()
            .find(|file| file.primary)
            .or(self.files.first())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side_of(client: ModrinthSideSupport, server: ModrinthSideSupport) -> Option<Side> {
        let project: ModrinthProject = serde_json::from_value(serde_json::json!({
            "id": "id",
            "slug": "slug",
            "title": "title",
            "description": "",
            "client_side": client,
            "server_side": server,
            "game_versions": [],
            "loaders": [],
            "versions": [],
        }))
        .unwrap();

        project.side()
    }

    #[test]
    fn a_side_modrinth_does_not_state_is_no_side() {
        use ModrinthSideSupport::{Optional, Required, Unknown, Unsupported};

        assert_eq!(side_of(Required, Unsupported), Some(Side::Client));
        assert_eq!(side_of(Unsupported, Optional), Some(Side::Server));
        assert_eq!(side_of(Required, Optional), Some(Side::Both));
        assert_eq!(side_of(Unknown, Unknown), None);
        assert_eq!(side_of(Required, Unknown), None);
    }
}
