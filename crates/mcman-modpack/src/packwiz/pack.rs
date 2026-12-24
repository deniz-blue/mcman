use std::collections::BTreeMap;

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use serde::{Deserialize, Serialize};

pub const PACK_TOML: &str = "pack.toml";
pub const INDEX_TOML: &str = "index.toml";
// unsup reads this from beside pack.toml, and only when `[versions]` names unsup.
pub const UNSUP_TOML: &str = "unsup.toml";
pub const PACKWIZ_IGNORE: &str = ".packwizignore";
pub const UNSUP_VERSION: &str = "unsup";

pub const PACK_FORMAT: &str = "packwiz:1.1.0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizPack {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub pack_format: String,
    pub index: PackwizIndexReference,
    pub versions: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizIndexReference {
    pub file: RelativePath,
    pub hash_format: ChecksumAlgorithm,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizIndex {
    pub hash_format: ChecksumAlgorithm,
    #[serde(default)]
    pub files: Vec<PackwizFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizFile {
    pub file: RelativePath,
    pub hash: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub metafile: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub preserve: bool,
}

fn is_false(flag: &bool) -> bool {
    !flag
}
