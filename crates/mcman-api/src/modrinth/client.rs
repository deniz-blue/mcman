use std::collections::HashMap;

use reqwest::{
    header::AUTHORIZATION,
    multipart::{Form, Part},
    Body,
};
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{
    modrinth::{
        ModrinthFileUpdates, ModrinthProject, ModrinthProjectId, ModrinthSearch, ModrinthSearchHit,
        ModrinthSearchResults, ModrinthVersion, ModrinthVersionId, ModrinthVersionType,
    },
    service::{Call, Service},
    ApiError,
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
    pub(crate) service: Service,
    token: Option<String>,
}

impl ModrinthClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, MODRINTH_API)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            service: Service::new(http, base_url),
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
        let call = self
            .service
            .post("v2/version")
            .with(|request| request.multipart(form));

        self.authorized(call)
            .send()
            .await?
            .accepted(self.token.as_deref().unwrap_or_default())
            .await?
            .json()
            .await
    }

    fn authorized(&self, call: Call) -> Call {
        call.with(|request| match &self.token {
            Some(token) => request.header(AUTHORIZATION, token),
            None => request,
        })
    }

    pub async fn project(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProject>, ApiError> {
        let call = self.service.get(format!("v2/project/{project}"));

        self.authorized(call).json_if_found().await
    }

    /// Modrinth returns these latest first.
    pub async fn versions(
        &self,
        project: &ModrinthProjectId,
        query: &ModrinthVersionQuery,
    ) -> Result<Option<Vec<ModrinthVersion>>, ApiError> {
        let call = self
            .service
            .get(format!("v2/project/{project}/version"))
            .query(&query.parameters());

        self.authorized(call).json_if_found().await
    }

    pub async fn version(
        &self,
        version: &ModrinthVersionId,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        let path = format!("v2/version/{version}");

        self.service.get(path).json_if_found().await
    }

    pub async fn projects_by_id(
        &self,
        projects: &[ModrinthProjectId],
    ) -> Result<Vec<ModrinthProject>, ApiError> {
        self.service
            .get("v2/projects")
            .query(&[("ids", json_list(projects))])
            .json()
            .await
    }

    pub async fn versions_by_id(
        &self,
        versions: &[ModrinthVersionId],
    ) -> Result<Vec<ModrinthVersion>, ApiError> {
        self.service
            .get("v2/versions")
            .query(&[("ids", json_list(versions))])
            .json()
            .await
    }

    /// Modrinth looks files up by sha1 or sha512 only.
    pub async fn version_of_file(
        &self,
        hash: &str,
        algorithm: ModrinthHashAlgorithm,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        self.service
            .get(format!("v2/version_file/{hash}"))
            .query(&[("algorithm", algorithm.name())])
            .json_if_found()
            .await
    }

    /// The answer maps each hash Modrinth knows to the version holding that file.
    pub async fn versions_of_files(
        &self,
        hashes: &[String],
        algorithm: ModrinthHashAlgorithm,
    ) -> Result<HashMap<String, ModrinthVersion>, ApiError> {
        let body = serde_json::json!({ "hashes": hashes, "algorithm": algorithm.name() });

        self.service
            .post("v2/version_files")
            .with(|request| request.json(&body))
            .json()
            .await
    }

    pub async fn search(
        &self,
        search: &ModrinthSearch,
    ) -> Result<Vec<ModrinthSearchHit>, ApiError> {
        let found: ModrinthSearchResults = self
            .service
            .get("v2/search")
            .query(&search.parameters())
            .json()
            .await?;

        Ok(found.hits)
    }

    /// The answer maps each sha512 Modrinth knows to the latest version that passes the filters.
    pub async fn latest_versions_of_files(
        &self,
        files: &ModrinthFileUpdates,
    ) -> Result<HashMap<String, ModrinthVersion>, ApiError> {
        self.service
            .post("v2/version_files/update")
            .with(|request| request.json(files))
            .json()
            .await
    }
}

fn json_list(ids: &[impl serde::Serialize]) -> String {
    serde_json::to_string(ids).expect("ids are strings")
}
