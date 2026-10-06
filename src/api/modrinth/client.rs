use reqwest_middleware::ClientWithMiddleware;
use serde::de::DeserializeOwned;

use crate::api::{
    get_json_if_found,
    modrinth::{ModrinthProjectId, ModrinthVersionId},
    ApiError, NO_QUERY,
};

pub const MODRINTH_API: &str = "https://api.modrinth.com";

#[derive(Clone, Debug, Default)]
pub struct ModrinthVersionQuery {
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub featured: Option<bool>,
}

impl ModrinthVersionQuery {
    pub fn parameters(&self) -> Vec<(&'static str, String)> {
        let mut parameters = Vec::new();

        if !self.loaders.is_empty() {
            parameters.push(("loaders", json_array(&self.loaders)));
        }

        if !self.game_versions.is_empty() {
            parameters.push(("game_versions", json_array(&self.game_versions)));
        }

        if let Some(featured) = self.featured {
            parameters.push(("featured", featured.to_string()));
        }

        parameters
    }
}

fn json_array(values: &[String]) -> String {
    serde_json::to_string(values).expect("a list of strings is always valid JSON")
}

pub struct ModrinthClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl ModrinthClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, MODRINTH_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub async fn project<T: DeserializeOwned>(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Option<T>, ApiError> {
        let url = format!("{}/v2/project/{project}", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    /// Modrinth returns these newest first.
    pub async fn versions<T: DeserializeOwned>(
        &self,
        project: &ModrinthProjectId,
        query: &ModrinthVersionQuery,
    ) -> Result<Option<T>, ApiError> {
        let url = format!("{}/v2/project/{project}/version", self.base_url);
        get_json_if_found(&self.http, &url, &query.parameters()).await
    }

    pub async fn version<T: DeserializeOwned>(
        &self,
        version: &ModrinthVersionId,
    ) -> Result<Option<T>, ApiError> {
        let url = format!("{}/v2/version/{version}", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }
}
