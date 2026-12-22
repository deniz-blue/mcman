use std::collections::HashMap;

use percent_encoding::utf8_percent_encode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{get_json_if_found, ApiError, NO_QUERY, PATH_SEGMENT};

pub const HANGAR_API: &str = "https://hangar.papermc.io/api/v1";
pub const RELEASE_CHANNEL: &str = "Release";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HangarPlatform {
    Paper,
    Waterfall,
    Velocity,
    #[serde(other)]
    Unknown,
}

impl HangarPlatform {
    pub fn name(self) -> &'static str {
        match self {
            Self::Paper => "PAPER",
            Self::Waterfall => "WATERFALL",
            Self::Velocity => "VELOCITY",
            Self::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarVersionPage {
    pub result: Vec<HangarVersion>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarVersion {
    pub name: String,
    pub downloads: HashMap<HangarPlatform, HangarDownload>,
}

/// Hangar either hosts the file, with `fileInfo` and `downloadUrl`, or only links to
/// `externalUrl`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangarDownload {
    pub file_info: Option<HangarFileInfo>,
    pub download_url: Option<String>,
    pub external_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangarFileInfo {
    pub name: String,
    pub size_bytes: u64,
    pub sha256_hash: String,
}

pub struct HangarClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl HangarClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, HANGAR_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn newest_release(
        &self,
        project: &str,
        platform: HangarPlatform,
        platform_version: Option<&str>,
    ) -> Result<Option<HangarVersionPage>, ApiError> {
        let url = format!("{}/projects/{project}/versions", self.base_url);
        let mut query = vec![
            ("channel", RELEASE_CHANNEL),
            ("platform", platform.name()),
            ("limit", "1"),
        ];
        query.extend(platform_version.map(|version| ("platformVersion", version)));

        get_json_if_found(&self.http, &url, &query).await
    }

    pub async fn version(
        &self,
        project: &str,
        version: &str,
    ) -> Result<Option<HangarVersion>, ApiError> {
        let url = format!(
            "{}/projects/{project}/versions/{}",
            self.base_url,
            utf8_percent_encode(version, PATH_SEGMENT),
        );

        get_json_if_found(&self.http, &url, NO_QUERY).await
    }
}
