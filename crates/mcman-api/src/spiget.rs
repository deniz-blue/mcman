use percent_encoding::utf8_percent_encode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{get_json_if_found, ApiError, PATH_SEGMENT};

pub const SPIGET_API: &str = "https://api.spiget.org/v2";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpigetResource {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub external: bool,
    #[serde(default)]
    pub premium: bool,
    pub file: SpigetFile,
    /// The newest version.
    pub version: SpigetId,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub likes: u64,
    pub author: Option<SpigetId>,
    #[serde(default)]
    pub tested_versions: Vec<String>,
    /// HTML in base64.
    pub description: Option<String>,
    pub source_code_link: Option<String>,
    pub donation_link: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SpigetId {
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpigetFileType {
    #[serde(rename = ".jar")]
    Jar,
    #[serde(rename = ".zip")]
    Zip,
    #[serde(rename = "external")]
    External,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpigetFile {
    #[serde(rename = "type")]
    pub kind: SpigetFileType,
    /// `resources/{slug}.{id}/download?version={version}`, on spigotmc.org.
    #[serde(default)]
    pub url: String,
    pub external_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpigetVersion {
    pub id: u64,
    pub name: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub release_date: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpigetAuthor {
    pub name: String,
}

pub struct SpigetClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl SpigetClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, SPIGET_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn resource(&self, resource: u64) -> Result<Option<SpigetResource>, ApiError> {
        let url = format!("{}/resources/{resource}", self.base_url);

        get_json_if_found(&self.http, &url, &()).await
    }

    pub async fn search(&self, text: &str, limit: u32) -> Result<Vec<SpigetResource>, ApiError> {
        let limit = limit.to_string();
        let mut query = vec![("sort", "-downloads"), ("size", &limit)];
        let url = match text.is_empty() {
            true => format!("{}/resources/free", self.base_url),
            false => {
                query.push(("field", "name"));

                format!(
                    "{}/search/resources/{}",
                    self.base_url,
                    utf8_percent_encode(text, PATH_SEGMENT)
                )
            }
        };
        let found = get_json_if_found(&self.http, &url, &query).await?;

        Ok(found.unwrap_or_default())
    }

    pub async fn newest_versions(
        &self,
        resource: u64,
        limit: u32,
    ) -> Result<Option<Vec<SpigetVersion>>, ApiError> {
        let url = format!("{}/resources/{resource}/versions", self.base_url);
        let limit = limit.to_string();
        let query = [("sort", "-releaseDate"), ("size", &limit)];

        get_json_if_found(&self.http, &url, &query).await
    }

    pub async fn version(
        &self,
        resource: u64,
        version: u64,
    ) -> Result<Option<SpigetVersion>, ApiError> {
        let url = format!("{}/resources/{resource}/versions/{version}", self.base_url);

        get_json_if_found(&self.http, &url, &()).await
    }

    pub async fn newest_version(&self, resource: u64) -> Result<Option<SpigetVersion>, ApiError> {
        let url = format!("{}/resources/{resource}/versions/latest", self.base_url);

        get_json_if_found(&self.http, &url, &()).await
    }

    pub async fn author(&self, author: u64) -> Result<Option<SpigetAuthor>, ApiError> {
        let url = format!("{}/authors/{author}", self.base_url);

        get_json_if_found(&self.http, &url, &()).await
    }

    pub fn icon_url(&self, resource: u64) -> String {
        format!("{}/resources/{resource}/icon", self.base_url)
    }

    /// The newest version comes from Spiget's own copy. An older one is only on SpigotMC, which
    /// Spiget fetches on request and often refuses.
    pub fn download_url(&self, resource: u64, version: u64, is_newest: bool) -> String {
        match is_newest {
            true => format!(
                "{}/resources/{resource}/download?version={version}",
                self.base_url
            ),
            false => format!(
                "{}/resources/{resource}/versions/{version}/download/proxy",
                self.base_url
            ),
        }
    }

    pub fn version_behind(&self, download_url: &str) -> Option<(u64, u64)> {
        let path = download_url.strip_prefix(&self.base_url)?;
        let path = path.strip_prefix("/resources/")?;
        let (resource, rest) = path.split_once('/')?;
        let version = match rest.strip_prefix("versions/") {
            Some(older) => older.strip_suffix("/download/proxy")?,
            None => rest.strip_prefix("download?version=")?,
        };

        Some((resource.parse().ok()?, version.parse().ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_address_says_which_version_it_is_for() {
        let http = reqwest_middleware::ClientBuilder::new(reqwest::Client::new()).build();
        let client = SpigetClient::new(http);

        for is_newest in [true, false] {
            let url = client.download_url(6245, 644618, is_newest);

            assert_eq!(client.version_behind(&url), Some((6245, 644618)), "{url}");
        }
        assert_eq!(client.version_behind("https://example.com/a.jar"), None);
    }
}
