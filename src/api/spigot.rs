use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json_if_found, ApiError, NO_QUERY};

pub const SPIGOT_HUB: &str = "https://hub.spigotmc.org";
pub const BUILD_TOOLS_JOB: &str = "BuildTools";
pub const BUILD_TOOLS_JAR: &str = "BuildTools.jar";

#[derive(Clone, Debug, Deserialize)]
pub struct SpigotVersion {
    #[serde(rename = "name")]
    pub build: String,
}

pub struct SpigotClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl SpigotClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, SPIGOT_HUB)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn version<T: DeserializeOwned>(
        &self,
        minecraft: &str,
    ) -> Result<Option<T>, ApiError> {
        let url = format!("{}/versions/{minecraft}.json", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    pub fn build_tools_jenkins_url(&self) -> String {
        format!("{}/jenkins", self.base_url)
    }
}
