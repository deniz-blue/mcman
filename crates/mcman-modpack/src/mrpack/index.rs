use std::collections::BTreeMap;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_types::Side;
use serde::{Deserialize, Serialize};

use crate::mrpack::MrpackError;

pub const INDEX_NAME: &str = "modrinth.index.json";
pub const FORMAT_VERSION: u32 = 1;

// modrinth.index.json wants a sha1 and a sha512 for every file it lists.
pub const INDEX_CHECKSUMS: [ChecksumAlgorithm; 2] =
    [ChecksumAlgorithm::Sha1, ChecksumAlgorithm::Sha512];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MrpackGame {
    Minecraft,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackIndex {
    pub format_version: u32,
    pub game: MrpackGame,
    pub version_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub files: Vec<MrpackFile>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackFile {
    pub path: RelativePath,
    pub hashes: Checksums,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<MrpackEnv>,
    pub downloads: Vec<String>,
    pub file_size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct MrpackEnv {
    pub client: MrpackSupport,
    pub server: MrpackSupport,
}

impl MrpackEnv {
    pub fn limited_to(side: Side) -> Option<Self> {
        let (client, server) = match side {
            Side::Client => (MrpackSupport::Required, MrpackSupport::Unsupported),
            Side::Server => (MrpackSupport::Unsupported, MrpackSupport::Required),
            Side::Both => return None,
        };

        Some(Self { client, server })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MrpackSupport {
    #[default]
    Required,
    Optional,
    Unsupported,
    #[serde(other)]
    Unknown,
}

impl MrpackFile {
    pub fn new(path: RelativePath, url: String, hashes: Checksums, file_size: u64) -> Self {
        Self {
            path,
            hashes,
            env: None,
            downloads: vec![url],
            file_size,
        }
    }

    pub fn supports(&self, side: Side) -> bool {
        let Some(env) = &self.env else {
            return true;
        };

        let support = match side {
            Side::Client => env.client,
            Side::Server => env.server,
            Side::Both => return true,
        };

        support != MrpackSupport::Unsupported
    }

    pub fn side(&self) -> Side {
        match (self.supports(Side::Client), self.supports(Side::Server)) {
            (true, false) => Side::Client,
            (false, true) => Side::Server,
            (true, true) | (false, false) => Side::Both,
        }
    }

    pub fn url(&self) -> Result<&str, MrpackError> {
        self.downloads
            .first()
            .map(String::as_str)
            .ok_or_else(|| MrpackError::NoDownloads {
                path: self.path.clone(),
            })
    }
}
