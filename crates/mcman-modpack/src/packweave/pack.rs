use std::collections::BTreeMap;

use mcman_io::relative_path::{RelativePath, RelativePathError};
use mcman_types::Side;
use serde::{Deserialize, Serialize};

use crate::packweave::content::{PackweaveContentType, PackweaveSide};

pub const MODPACK_JSON: &str = "modpack.json";
pub const INDEX_JSON: &str = "index.json";
pub const CONTENT_FOLDER: &str = "content";
pub const OVERRIDES_FOLDER: &str = "overrides";
pub const FORMAT_VERSION: u32 = 1;
pub const NO_LOADER: &str = "vanilla";
pub const DEFAULT_VERSION: &str = "1.0.0";
pub const DEFAULT_CHANNEL: &str = "release";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackweaveManifest {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    pub minecraft: String,
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datapacks: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub override_sides: BTreeMap<String, PackweaveSide>,
    #[serde(default)]
    pub format_version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackweaveIndex {
    pub files: Vec<PackweaveIndexFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackweaveIndexFile {
    pub path: RelativePath,
    pub sha1: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<PackweaveSide>,
}

impl PackweaveManifest {
    pub fn folder_in_game(
        &self,
        kind: PackweaveContentType,
    ) -> Result<RelativePath, RelativePathError> {
        let folder = match (kind, &self.datapacks) {
            (PackweaveContentType::Datapack, Some(custom)) => custom,
            _ => kind.folder_in_game(),
        };

        RelativePath::parse(folder)
    }
}

impl PackweaveIndexFile {
    pub fn content_type(&self) -> Option<PackweaveContentType> {
        let inside = self.path.as_path().strip_prefix(CONTENT_FOLDER).ok()?;
        if inside.extension()? != "json" {
            return None;
        }
        let folder = inside.parent()?;

        PackweaveContentType::ALL
            .into_iter()
            .find(|kind| folder.as_os_str() == kind.folder_in_pack())
    }

    pub fn copied_to(&self) -> Option<RelativePath> {
        let path = self.path.to_string();
        if let Some(inside) = path.strip_prefix(OVERRIDES_FOLDER) {
            return RelativePath::parse(inside.strip_prefix('/')?).ok();
        }
        let is_document = !path.contains('/') && path.to_lowercase().ends_with(".md");

        is_document.then(|| self.path.clone())
    }

    pub fn runs_on(&self) -> Side {
        match self.side {
            Some(PackweaveSide::Client) => Side::Client,
            Some(PackweaveSide::Server) => Side::Server,
            Some(PackweaveSide::Auto | PackweaveSide::Both) | None => Side::Both,
        }
    }
}

fn default_version() -> String {
    DEFAULT_VERSION.to_owned()
}

fn default_channel() -> String {
    DEFAULT_CHANNEL.to_owned()
}
