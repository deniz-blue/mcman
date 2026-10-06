use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json, ApiError, NO_QUERY};

pub const MOJANG_PISTON_META: &str = "https://piston-meta.mojang.com";

#[derive(Clone, Debug, Deserialize)]
pub struct MojangVersionManifest {
    pub latest: MojangLatestVersions,
    pub versions: Vec<MojangVersion>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MojangLatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MojangVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: MojangVersionType,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MojangVersionType {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
    #[serde(other)]
    Unknown,
}

pub struct MojangClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl MojangClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, MOJANG_PISTON_META)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn version_manifest<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        let url = format!("{}/mc/game/version_manifest_v2.json", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }
}
