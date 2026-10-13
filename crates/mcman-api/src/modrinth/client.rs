use reqwest_middleware::ClientWithMiddleware;

use crate::{
    get_json, get_json_if_found,
    modrinth::{ModrinthProject, ModrinthProjectId, ModrinthVersion, ModrinthVersionId},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModrinthHashAlgorithm {
    Sha1,
    Sha512,
}

impl ModrinthHashAlgorithm {
    pub fn of_hex_digest(hash: &str) -> Option<Self> {
        match hash.len() {
            40 => Some(Self::Sha1),
            128 => Some(Self::Sha512),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha512 => "sha512",
        }
    }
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

    pub async fn project(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProject>, ApiError> {
        let url = format!("{}/v2/project/{project}", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    /// Modrinth returns these newest first.
    pub async fn versions(
        &self,
        project: &ModrinthProjectId,
        query: &ModrinthVersionQuery,
    ) -> Result<Option<Vec<ModrinthVersion>>, ApiError> {
        let url = format!("{}/v2/project/{project}/version", self.base_url);
        get_json_if_found(&self.http, &url, &query.parameters()).await
    }

    pub async fn version(
        &self,
        version: &ModrinthVersionId,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        let url = format!("{}/v2/version/{version}", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    pub async fn projects_by_id(
        &self,
        projects: &[ModrinthProjectId],
    ) -> Result<Vec<ModrinthProject>, ApiError> {
        let url = format!("{}/v2/projects", self.base_url);
        get_json(&self.http, &url, &[("ids", json_list(projects))]).await
    }

    pub async fn versions_by_id(
        &self,
        versions: &[ModrinthVersionId],
    ) -> Result<Vec<ModrinthVersion>, ApiError> {
        let url = format!("{}/v2/versions", self.base_url);
        get_json(&self.http, &url, &[("ids", json_list(versions))]).await
    }

    /// Modrinth looks files up by sha1 or sha512 only.
    pub async fn version_of_file(
        &self,
        hash: &str,
        algorithm: ModrinthHashAlgorithm,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        let url = format!("{}/v2/version_file/{hash}", self.base_url);
        let query = [("algorithm", algorithm.name().to_owned())];
        get_json_if_found(&self.http, &url, &query).await
    }
}

fn json_list(ids: &[impl serde::Serialize]) -> String {
    serde_json::to_string(ids).expect("ids are strings")
}
