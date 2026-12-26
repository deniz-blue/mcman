use std::collections::HashMap;

use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{get_json_if_found, ApiError, NO_QUERY};

pub const FILL_API: &str = "https://fill.papermc.io/v3";
pub const SERVER_DOWNLOAD: &str = "server:default";

#[derive(Deserialize)]
struct VersionList {
    versions: Vec<PaperMcVersion>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaperMcVersion {
    pub version: PaperMcVersionInfo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaperMcVersionInfo {
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaperMcChannel {
    Alpha,
    Beta,
    Stable,
    Recommended,
    #[serde(other)]
    Unknown,
}

impl PaperMcChannel {
    fn rank(self) -> u8 {
        match self {
            Self::Stable | Self::Recommended => 2,
            Self::Beta => 1,
            Self::Alpha | Self::Unknown => 0,
        }
    }

    pub fn is_at_least(self, floor: Self) -> bool {
        self.rank() >= floor.rank()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaperMcBuild {
    pub id: u64,
    pub channel: PaperMcChannel,
    pub downloads: HashMap<String, PaperMcDownload>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaperMcDownload {
    pub name: String,
    pub checksums: PaperMcChecksums,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaperMcChecksums {
    pub sha256: String,
}

pub struct PaperMcClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl PaperMcClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, FILL_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    /// Latest first.
    pub async fn versions(&self, project: &str) -> Result<Option<Vec<PaperMcVersion>>, ApiError> {
        let url = format!("{}/projects/{project}/versions", self.base_url);
        let list: Option<VersionList> = get_json_if_found(&self.http, &url, NO_QUERY).await?;

        Ok(list.map(|list| list.versions))
    }

    /// Latest first.
    pub async fn builds(
        &self,
        project: &str,
        version: &str,
    ) -> Result<Option<Vec<PaperMcBuild>>, ApiError> {
        let url = format!(
            "{}/projects/{project}/versions/{version}/builds",
            self.base_url
        );

        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    pub async fn build(
        &self,
        project: &str,
        version: &str,
        build: &str,
    ) -> Result<Option<PaperMcBuild>, ApiError> {
        let url = format!(
            "{}/projects/{project}/versions/{version}/builds/{build}",
            self.base_url
        );

        get_json_if_found(&self.http, &url, NO_QUERY).await
    }
}
