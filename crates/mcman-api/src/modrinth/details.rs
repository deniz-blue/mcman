use serde::{Deserialize, Serialize};

use crate::{
    get_json, get_json_if_found,
    modrinth::{
        ModrinthClient, ModrinthProjectId, ModrinthSideSupport, ModrinthVersion,
        ModrinthVersionQuery,
    },
    ApiError, NO_QUERY,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthProjectDetails {
    pub id: ModrinthProjectId,
    pub slug: String,
    pub project_type: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub categories: Vec<String>,
    #[serde(default)]
    pub additional_categories: Vec<String>,
    pub client_side: ModrinthSideSupport,
    pub server_side: ModrinthSideSupport,
    pub license: ModrinthLicense,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub followers: u64,
    #[serde(default)]
    pub gallery: Vec<ModrinthGalleryImage>,
    pub source_url: Option<String>,
    pub issues_url: Option<String>,
    pub wiki_url: Option<String>,
    pub discord_url: Option<String>,
    #[serde(default)]
    pub donation_urls: Vec<ModrinthDonationLink>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthLicense {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthGalleryImage {
    pub url: String,
    pub raw_url: Option<String>,
    #[serde(default)]
    pub featured: bool,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub ordering: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthDonationLink {
    pub platform: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthMember {
    pub user: ModrinthUser,
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthUser {
    pub username: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModrinthVersionDetails {
    #[serde(flatten)]
    pub version: ModrinthVersion,
    pub changelog: Option<String>,
}

impl ModrinthClient {
    pub async fn project_details(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProjectDetails>, ApiError> {
        let url = format!("{}/v2/project/{project}", self.base_url);
        get_json_if_found(&self.http, &url, NO_QUERY).await
    }

    pub async fn members(
        &self,
        project: &ModrinthProjectId,
    ) -> Result<Vec<ModrinthMember>, ApiError> {
        let url = format!("{}/v2/project/{project}/members", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }

    pub async fn version_details(
        &self,
        project: &ModrinthProjectId,
        query: &ModrinthVersionQuery,
    ) -> Result<Vec<ModrinthVersionDetails>, ApiError> {
        let url = format!("{}/v2/project/{project}/version", self.base_url);
        get_json(&self.http, &url, &query.parameters()).await
    }
}
