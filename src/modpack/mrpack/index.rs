use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        relative_path::RelativePath,
    },
    modpack::mrpack::MrpackError,
    package::source::download::Download,
    platform::Side,
};

pub const INDEX_NAME: &str = "modrinth.index.json";
pub const FORMAT_VERSION: u32 = 1;
pub const GAME: &str = "minecraft";

// modrinth.index.json wants a sha1 and a sha512 for every file it lists.
pub const INDEX_CHECKSUMS: [ChecksumAlgorithm; 2] =
    [ChecksumAlgorithm::Sha1, ChecksumAlgorithm::Sha512];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackIndex {
    pub format_version: u32,
    pub game: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MrpackSupport {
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
        };

        support != MrpackSupport::Unsupported
    }

    pub fn to_download(&self) -> Result<Download, MrpackError> {
        let Some(url) = self.downloads.first() else {
            return Err(MrpackError::NoDownloads {
                path: self.path.clone(),
            });
        };

        Ok(Download {
            url: url.clone(),
            path: self.path.clone(),
            checksums: self.hashes.clone(),
            size: Some(self.file_size),
        })
    }
}
