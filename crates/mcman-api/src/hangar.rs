use std::collections::HashMap;

use percent_encoding::utf8_percent_encode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{get_json, get_json_if_found, get_text_if_found, ApiError, NO_QUERY, PATH_SEGMENT};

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
#[serde(rename_all = "camelCase")]
pub struct HangarVersion {
    pub name: String,
    pub downloads: HashMap<HangarPlatform, HangarDownload>,
    #[serde(default)]
    pub created_at: String,
    /// The changelog, in Markdown.
    pub description: Option<String>,
    pub channel: Option<HangarChannel>,
    #[serde(default)]
    pub plugin_dependencies: HashMap<HangarPlatform, Vec<HangarDependency>>,
    #[serde(default)]
    pub platform_dependencies: HashMap<HangarPlatform, Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarChannel {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangarDependency {
    pub name: String,
    /// Absent for a plugin that is not on Hangar, which has an `external_url`.
    pub project_id: Option<u64>,
    #[serde(default)]
    pub required: bool,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarProjectPage {
    pub result: Vec<HangarProject>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangarProject {
    pub name: String,
    pub namespace: HangarNamespace,
    pub description: String,
    pub stats: HangarStats,
    pub id: Option<u64>,
    pub avatar_url: Option<String>,
    pub category: Option<String>,
    pub settings: Option<HangarSettings>,
}

impl HangarProject {
    pub fn page_url(&self) -> String {
        format!(
            "https://hangar.papermc.io/{}/{}",
            self.namespace.owner, self.namespace.slug
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarSettings {
    #[serde(default)]
    pub links: Vec<HangarLinkGroup>,
    pub license: Option<HangarLicense>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarLinkGroup {
    #[serde(default)]
    pub links: Vec<HangarLink>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarLink {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarLicense {
    pub name: Option<String>,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarNamespace {
    pub owner: String,
    pub slug: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HangarStats {
    pub downloads: u64,
    #[serde(default)]
    pub stars: u64,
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

    pub async fn search(
        &self,
        text: &str,
        platform: HangarPlatform,
        platform_version: Option<&str>,
        limit: u32,
    ) -> Result<Vec<HangarProject>, ApiError> {
        let url = format!("{}/projects", self.base_url);
        let limit = limit.to_string();
        let mut query = vec![("platform", platform.name()), ("limit", &limit)];
        query.extend(platform_version.map(|version| ("version", version)));
        if text.is_empty() {
            // Hangar sorts "-downloads" with the most downloaded first.
            query.push(("sort", "-downloads"));
        } else {
            query.push(("query", text));
        }
        let found: HangarProjectPage = get_json(&self.http, &url, &query).await?;

        Ok(found.result)
    }

    pub async fn project(&self, slug: &str) -> Result<Option<HangarProject>, ApiError> {
        let url = format!(
            "{}/projects/{}",
            self.base_url,
            utf8_percent_encode(slug, PATH_SEGMENT)
        );

        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    /// The front page of a project, in Markdown.
    pub async fn main_page(&self, project: &str) -> Result<Option<String>, ApiError> {
        let url = format!(
            "{}/pages/main/{}",
            self.base_url,
            utf8_percent_encode(project, PATH_SEGMENT)
        );

        get_text_if_found(&self.http, &url).await
    }

    /// The latest first.
    pub async fn versions(
        &self,
        project: &str,
        platform: HangarPlatform,
        platform_version: Option<&str>,
    ) -> Result<Option<HangarVersionPage>, ApiError> {
        let mut query = vec![("platform", platform.name()), ("limit", "25")];
        query.extend(platform_version.map(|version| ("platformVersion", version)));

        get_json_if_found(&self.http, &self.versions_url(project), &query).await
    }

    pub async fn latest_release(
        &self,
        project: &str,
        platform: HangarPlatform,
        platform_version: Option<&str>,
    ) -> Result<Option<HangarVersionPage>, ApiError> {
        let mut query = vec![
            ("channel", RELEASE_CHANNEL),
            ("platform", platform.name()),
            ("limit", "1"),
        ];
        query.extend(platform_version.map(|version| ("platformVersion", version)));

        get_json_if_found(&self.http, &self.versions_url(project), &query).await
    }

    pub async fn version(
        &self,
        project: &str,
        version: &str,
    ) -> Result<Option<HangarVersion>, ApiError> {
        let url = format!(
            "{}/{}",
            self.versions_url(project),
            utf8_percent_encode(version, PATH_SEGMENT),
        );

        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    fn versions_url(&self, project: &str) -> String {
        format!(
            "{}/projects/{}/versions",
            self.base_url,
            utf8_percent_encode(project, PATH_SEGMENT)
        )
    }
}
