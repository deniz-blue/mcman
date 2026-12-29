use percent_encoding::utf8_percent_encode;
use serde::{Deserialize, Serialize};

use crate::{ApiError, PATH_SEGMENT};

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

client_of!(SpigetClient, SPIGET_API);

impl SpigetClient {
    pub async fn resource(&self, resource: u64) -> Result<Option<SpigetResource>, ApiError> {
        let path = format!("resources/{resource}");

        self.service.get(path).json_if_found().await
    }

    pub async fn search(&self, text: &str, limit: u32) -> Result<Vec<SpigetResource>, ApiError> {
        let limit = limit.to_string();
        let mut query = vec![("sort", "-downloads"), ("size", &limit)];
        let path = if text.is_empty() {
            "resources/free".to_owned()
        } else {
            query.push(("field", "name"));

            format!(
                "search/resources/{}",
                utf8_percent_encode(text, PATH_SEGMENT)
            )
        };
        let found = self.service.get(path).query(&query).json_if_found().await?;

        Ok(found.unwrap_or_default())
    }

    pub async fn newest_versions(
        &self,
        resource: u64,
        limit: u32,
    ) -> Result<Option<Vec<SpigetVersion>>, ApiError> {
        let limit = limit.to_string();

        self.service
            .get(format!("resources/{resource}/versions"))
            .query(&[("sort", "-releaseDate"), ("size", &limit)])
            .json_if_found()
            .await
    }

    pub async fn version(
        &self,
        resource: u64,
        version: u64,
    ) -> Result<Option<SpigetVersion>, ApiError> {
        let path = format!("resources/{resource}/versions/{version}");

        self.service.get(path).json_if_found().await
    }

    pub async fn newest_version(&self, resource: u64) -> Result<Option<SpigetVersion>, ApiError> {
        let path = format!("resources/{resource}/versions/latest");

        self.service.get(path).json_if_found().await
    }

    pub async fn author(&self, author: u64) -> Result<Option<SpigetAuthor>, ApiError> {
        let path = format!("authors/{author}");

        self.service.get(path).json_if_found().await
    }

    pub fn icon_url(&self, resource: u64) -> String {
        self.service.url(format!("resources/{resource}/icon"))
    }

    /// The newest version comes from Spiget's own copy. An older one is only on SpigotMC, which
    /// Spiget fetches on request and often refuses.
    pub fn download_url(&self, resource: u64, version: u64, is_newest: bool) -> String {
        if is_newest {
            self.service
                .url(format!("resources/{resource}/download?version={version}"))
        } else {
            self.service.url(format!(
                "resources/{resource}/versions/{version}/download/proxy"
            ))
        }
    }

    pub fn version_behind(&self, download_url: &str) -> Option<(u64, u64)> {
        let path = download_url.strip_prefix(&self.service.base_url)?;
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
            let url = client.download_url(6245, 644_618, is_newest);

            assert_eq!(client.version_behind(&url), Some((6245, 644_618)), "{url}");
        }
        assert_eq!(client.version_behind("https://example.com/a.jar"), None);
    }
}
