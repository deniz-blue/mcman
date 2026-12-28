use std::collections::HashMap;

use reqwest::{
    header::AUTHORIZATION,
    multipart::{Form, Part},
    Body,
};
use reqwest_middleware::{ClientWithMiddleware, RequestBuilder};
use serde::{Deserialize, Serialize};

use crate::{
    accepted, get_json, get_json_if_found,
    modrinth::{
        ModrinthFileUpdates, ModrinthProject, ModrinthProjectId, ModrinthSearch, ModrinthSearchHit,
        ModrinthSearchResults, ModrinthVersion, ModrinthVersionId, ModrinthVersionType,
    },
    post_json, read_json, read_json_if_found, send, ApiError, NO_QUERY,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Clone, Debug, Serialize)]
pub struct ModrinthNewVersion {
    pub project_id: ModrinthProjectId,
    pub name: String,
    pub version_number: String,
    pub changelog: String,
    pub version_type: ModrinthVersionType,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModrinthCreatedVersion {
    pub id: ModrinthVersionId,
}

#[derive(Serialize)]
struct VersionUpload<'a> {
    #[serde(flatten)]
    version: &'a ModrinthNewVersion,
    dependencies: [(); 0],
    featured: bool,
    file_parts: [&'static str; 1],
    primary_file: &'static str,
}

pub struct ModrinthClient {
    pub(crate) http: ClientWithMiddleware,
    pub(crate) base_url: String,
    token: Option<String>,
}

impl ModrinthClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, MODRINTH_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
            token: None,
        }
    }

    /// Give a client with a token one without an HTTP cache, so the token is never written to
    /// disk. Only reading a project, listing its versions and adding one send it.
    pub fn with_token(mut self, token: Option<String>) -> Self {
        self.token = token;
        self
    }

    pub async fn create_version(
        &self,
        version: &ModrinthNewVersion,
        file_name: String,
        file: Body,
        length: u64,
    ) -> Result<ModrinthCreatedVersion, ApiError> {
        let url = format!("{}/v2/version", self.base_url);
        let data = serde_json::to_string(&VersionUpload {
            version,
            dependencies: [],
            featured: false,
            file_parts: ["file"],
            primary_file: "file",
        })
        .expect("a version is always valid JSON");
        let form = Form::new().text("data", data).part(
            "file",
            Part::stream_with_length(file, length).file_name(file_name),
        );
        let response = send(self.authorized(self.http.post(&url)).multipart(form), &url).await?;
        let response = accepted(response, &url, self.token.as_deref().unwrap_or_default()).await?;

        read_json(response, &url).await
    }

    fn authorized(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.token {
            Some(token) => request.header(AUTHORIZATION, token),
            None => request,
        }
    }

    pub async fn project(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProject>, ApiError> {
        let url = format!("{}/v2/project/{project}", self.base_url);
        read_json_if_found(self.authorized(self.http.get(&url)), &url).await
    }

    /// Modrinth returns these latest first.
    pub async fn versions(
        &self,
        project: &ModrinthProjectId,
        query: &ModrinthVersionQuery,
    ) -> Result<Option<Vec<ModrinthVersion>>, ApiError> {
        let url = format!("{}/v2/project/{project}/version", self.base_url);
        let request = self.http.get(&url).query(&query.parameters());
        read_json_if_found(self.authorized(request), &url).await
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

    /// The answer maps each hash Modrinth knows to the version holding that file.
    pub async fn versions_of_files(
        &self,
        hashes: &[String],
        algorithm: ModrinthHashAlgorithm,
    ) -> Result<HashMap<String, ModrinthVersion>, ApiError> {
        let url = format!("{}/v2/version_files", self.base_url);
        let body = serde_json::json!({ "hashes": hashes, "algorithm": algorithm.name() });
        post_json(&self.http, &url, &body).await
    }

    pub async fn search(
        &self,
        search: &ModrinthSearch,
    ) -> Result<Vec<ModrinthSearchHit>, ApiError> {
        let url = format!("{}/v2/search", self.base_url);
        let found: ModrinthSearchResults = get_json(&self.http, &url, &search.parameters()).await?;

        Ok(found.hits)
    }

    /// The answer maps each sha512 Modrinth knows to the latest version that passes the filters.
    pub async fn latest_versions_of_files(
        &self,
        files: &ModrinthFileUpdates,
    ) -> Result<HashMap<String, ModrinthVersion>, ApiError> {
        let url = format!("{}/v2/version_files/update", self.base_url);
        post_json(&self.http, &url, files).await
    }
}

fn json_list(ids: &[impl serde::Serialize]) -> String {
    serde_json::to_string(ids).expect("ids are strings")
}
