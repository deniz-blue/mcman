use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json, ApiError, NO_QUERY};

pub const FABRIC_META: &str = "https://meta.fabricmc.net";

#[derive(Clone, Debug, Deserialize)]
pub struct FabricLoaderVersion {
    pub version: String,
    #[serde(default)]
    pub stable: bool,
}

pub struct FabricMetaClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl FabricMetaClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, FABRIC_META)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    /// Newest first.
    pub async fn loader_versions<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        let url = format!("{}/v2/versions/loader", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }
}
