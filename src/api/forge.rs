use std::collections::BTreeMap;

use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json, ApiError, NO_QUERY};

pub const FORGE_FILES: &str = "https://files.minecraftforge.net";

#[derive(Clone, Debug, Deserialize)]
pub struct ForgePromotions {
    pub promos: BTreeMap<String, String>,
}

impl ForgePromotions {
    pub fn latest_for(&self, minecraft: &str) -> Option<&str> {
        self.promos
            .get(&format!("{minecraft}-latest"))
            .map(String::as_str)
    }
}

pub struct ForgeClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl ForgeClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, FORGE_FILES)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn promotions<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        let url = format!(
            "{}/net/minecraftforge/forge/promotions_slim.json",
            self.base_url
        );
        get_json(&self.http, &url, NO_QUERY).await
    }
}
