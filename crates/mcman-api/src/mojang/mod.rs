use mcman_io::checksum::{ChecksumAlgorithm, Checksums};
use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::{service::Call, ApiError};

pub const MOJANG_PISTON_META: &str = "https://piston-meta.mojang.com";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangVersionManifest {
    pub latest: MojangLatestVersions,
    pub versions: Vec<MojangVersion>,
}

impl MojangVersionManifest {
    pub fn find(&self, id: &str) -> Option<&MojangVersion> {
        self.versions.iter().find(|version| version.id == id)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangLatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: MojangVersionType,
    pub url: String,
    pub sha1: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MojangVersionType {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, Deserialize)]
pub struct MojangVersionDetails {
    pub downloads: MojangVersionDownloads,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MojangVersionDownloads {
    pub server: Option<MojangDownload>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MojangDownload {
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

client_of!(MojangClient, MOJANG_PISTON_META);

impl MojangClient {
    pub async fn version_manifest(&self) -> Result<MojangVersionManifest, ApiError> {
        self.service
            .get("mc/game/version_manifest_v2.json")
            .json()
            .await
    }

    pub async fn version_details(
        &self,
        version: &MojangVersion,
    ) -> Result<MojangVersionDetails, ApiError> {
        let checksums =
            Checksums::new(ChecksumAlgorithm::Sha1, version.sha1.clone()).map_err(|source| {
                ApiError::InvalidChecksum {
                    url: version.url.clone(),
                    source,
                }
            })?;
        let bytes = Call::new(&self.service.http, Method::GET, &version.url)
            .bytes()
            .await?;

        checksums
            .verify(&version.url, &bytes)
            .map_err(|mismatch| ApiError::ChecksumMismatch(Box::new(mismatch)))?;

        serde_json::from_slice(&bytes).map_err(|source| ApiError::InvalidJson {
            url: version.url.clone(),
            source,
        })
    }
}
