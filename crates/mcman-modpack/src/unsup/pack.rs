use mcman_types::Side;
use serde::{Deserialize, Serialize};

pub const MANIFEST_JSON: &str = "manifest.json";
pub const BOOTSTRAP_JSON: &str = "bootstrap.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnsupManifestFormat {
    #[serde(rename = "root-1")]
    Root,
    #[serde(rename = "bootstrap-1")]
    Bootstrap,
    #[serde(rename = "update-1")]
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnsupHashFunction {
    #[serde(rename = "SHA-2 256")]
    Sha256,
}

pub fn blob_path(hash: &str) -> String {
    format!("blobs/{}/{hash}", &hash[..2])
}

pub fn update_path(code: u32) -> String {
    format!("versions/{code}.json")
}

pub fn code_of_update(path: &str) -> Option<u32> {
    path.strip_prefix("versions/")?
        .strip_suffix(".json")?
        .parse()
        .ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnsupEnv {
    Client,
    Server,
}

impl UnsupEnv {
    pub const ALL: [Self; 2] = [Self::Client, Self::Server];

    pub fn of_side(side: Side) -> Vec<Self> {
        match side {
            Side::Client => vec![Self::Client],
            Side::Server => vec![Self::Server],
            Side::Both => Self::ALL.to_vec(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupVersion {
    pub name: String,
    pub code: u32,
}

#[derive(Serialize, Deserialize)]
pub struct UnsupManifest {
    pub unsup_manifest: UnsupManifestFormat,
    pub name: String,
    pub versions: UnsupVersions,
}

#[derive(Serialize, Deserialize)]
pub struct UnsupVersions {
    pub current: UnsupVersion,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupFile {
    pub path: String,
    pub hash: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub envs: Vec<UnsupEnv>,
}

#[derive(Serialize, Deserialize)]
pub struct UnsupBootstrap {
    pub unsup_manifest: UnsupManifestFormat,
    pub version: UnsupVersion,
    pub hash_function: UnsupHashFunction,
    pub files: Vec<UnsupFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnsupChange {
    pub path: String,
    pub from_hash: Option<String>,
    pub from_size: u64,
    pub to_hash: Option<String>,
    pub to_size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub envs: Vec<UnsupEnv>,
}

#[derive(Serialize, Deserialize)]
pub struct UnsupUpdate {
    pub unsup_manifest: UnsupManifestFormat,
    pub hash_function: UnsupHashFunction,
    pub changes: Vec<UnsupChange>,
}
