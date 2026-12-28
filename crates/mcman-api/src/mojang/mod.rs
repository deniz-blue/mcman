use std::path::Path;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    download::{download_file, FileDownload},
};
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{get_bytes, get_json, ApiError, NO_QUERY};

mod rules;
mod version;

pub use rules::*;
pub use version::*;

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

    pub async fn version_manifest(&self) -> Result<MojangVersionManifest, ApiError> {
        let url = format!("{}/mc/game/version_manifest_v2.json", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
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
        let bytes = get_bytes(&self.http, &version.url).await?;

        checksums
            .verify(&version.url, &bytes)
            .map_err(|mismatch| ApiError::ChecksumMismatch(Box::new(mismatch)))?;

        serde_json::from_slice(&bytes).map_err(|source| ApiError::InvalidJson {
            url: version.url.clone(),
            source,
        })
    }

    pub async fn download(
        &self,
        download: &MojangDownload,
        destination: &Path,
    ) -> Result<FileDownload, ApiError> {
        download_listed(&self.http, download, destination).await
    }
}

pub(crate) async fn download_listed(
    http: &ClientWithMiddleware,
    download: &MojangDownload,
    destination: &Path,
) -> Result<FileDownload, ApiError> {
    let checksums = download
        .checksums()
        .map_err(|source| ApiError::InvalidChecksum {
            url: download.url.clone(),
            source,
        })?;

    Ok(download_file(
        http,
        &download.url,
        destination,
        Some(download.size),
        Some(&checksums),
    )
    .await?)
}
