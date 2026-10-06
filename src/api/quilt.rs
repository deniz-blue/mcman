use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json, ApiError, NO_QUERY};

pub const QUILT_META: &str = "https://meta.quiltmc.org";

#[derive(Clone, Debug, Deserialize)]
pub struct QuiltLoaderVersion {
    pub version: String,
}

impl QuiltLoaderVersion {
    /// Quilt marks pre-releases only by a `-` suffix in the version.
    pub fn is_stable(&self) -> bool {
        !self.version.contains('-')
    }
}

pub struct QuiltMetaClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl QuiltMetaClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, QUILT_META)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    /// Newest first.
    pub async fn loader_versions<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        let url = format!("{}/v3/versions/loader", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }
}
