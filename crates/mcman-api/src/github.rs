use percent_encoding::utf8_percent_encode;
use reqwest::{
    header::{ACCEPT, AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE},
    Body, Response, StatusCode,
};
use reqwest_middleware::{ClientWithMiddleware, RequestBuilder};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{accepted, read_json, read_text, send, successful, ApiError, PATH_SEGMENT};

pub const GITHUB_API: &str = "https://api.github.com";

const API_VERSION: &str = "2022-11-28";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubRelease {
    #[serde(default)]
    pub id: u64,
    /// A URI template ending in `{?name,label}`.
    #[serde(default)]
    pub upload_url: String,
    pub tag_name: String,
    pub assets: Vec<GitHubAsset>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    pub published_at: Option<String>,
    /// The release notes, in Markdown.
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubRepository {
    pub full_name: String,
    pub description: Option<String>,
    pub stargazers_count: u64,
    #[serde(default)]
    pub topics: Vec<String>,
    pub license: Option<GitHubLicense>,
    pub owner: Option<GitHubOwner>,
    pub homepage: Option<String>,
    #[serde(default)]
    pub has_issues: bool,
}

impl GitHubRepository {
    pub fn page_url(&self) -> String {
        format!("https://github.com/{}", self.full_name)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubLicense {
    pub spdx_id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubOwner {
    pub login: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitHubNewRelease {
    pub tag_name: String,
    pub name: String,
    pub body: String,
    pub prerelease: bool,
}

#[derive(Serialize)]
struct Draft<'a> {
    #[serde(flatten)]
    release: &'a GitHubNewRelease,
    draft: bool,
}

#[derive(Deserialize)]
struct RepositorySearch {
    items: Vec<GitHubRepository>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitHubAssetState {
    #[default]
    Uploaded,
    // What GitHub leaves behind after an upload that failed.
    Starter,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubAsset {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub state: GitHubAssetState,
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// `sha256:<hex>`, absent on uploads from before GitHub recorded it.
    pub digest: Option<String>,
    #[serde(default)]
    pub download_count: u64,
}

impl GitHubAsset {
    pub fn sha256(&self) -> Option<&str> {
        self.digest.as_deref()?.strip_prefix("sha256:")
    }
}

pub struct GitHubClient {
    http: ClientWithMiddleware,
    base_url: String,
    token: Option<String>,
}

impl GitHubClient {
    /// With a token, give it a client without an HTTP cache, so the token is never written
    /// to disk.
    pub fn new(http: ClientWithMiddleware, token: Option<String>) -> Self {
        Self::with_base_url(http, GITHUB_API, token)
    }

    pub fn with_base_url(
        http: ClientWithMiddleware,
        base_url: impl Into<String>,
        token: Option<String>,
    ) -> Self {
        Self {
            http,
            base_url: base_url.into(),
            token,
        }
    }

    /// The latest release that is neither a draft nor a pre-release.
    pub async fn latest_release(
        &self,
        owner: &str,
        repository: &str,
    ) -> Result<Option<GitHubRelease>, ApiError> {
        self.release(format!(
            "{}/repos/{owner}/{repository}/releases/latest",
            self.base_url
        ))
        .await
    }

    pub async fn release_by_tag(
        &self,
        owner: &str,
        repository: &str,
        tag: &str,
    ) -> Result<Option<GitHubRelease>, ApiError> {
        self.release(format!(
            "{}/repos/{owner}/{repository}/releases/tags/{}",
            self.base_url,
            utf8_percent_encode(tag, PATH_SEGMENT),
        ))
        .await
    }

    pub async fn releases(
        &self,
        owner: &str,
        repository: &str,
    ) -> Result<Option<Vec<GitHubRelease>>, ApiError> {
        let url = format!("{}/repos/{owner}/{repository}/releases", self.base_url);

        self.get(url, &[("per_page", "30")]).await
    }

    pub async fn create_draft_release(
        &self,
        owner: &str,
        repository: &str,
        release: &GitHubNewRelease,
    ) -> Result<GitHubRelease, ApiError> {
        let url = format!("{}/repos/{owner}/{repository}/releases", self.base_url);
        let request = self.http.post(&url).json(&Draft {
            release,
            draft: true,
        });
        let response = self.written(request, &url).await?;

        read_json(response, &url).await
    }

    pub async fn publish_release(
        &self,
        owner: &str,
        repository: &str,
        release: u64,
    ) -> Result<GitHubRelease, ApiError> {
        let url = format!(
            "{}/repos/{owner}/{repository}/releases/{release}",
            self.base_url
        );
        let request = self
            .http
            .patch(&url)
            .json(&serde_json::json!({ "draft": false }));
        let response = self.written(request, &url).await?;

        read_json(response, &url).await
    }

    pub async fn upload_asset(
        &self,
        release: &GitHubRelease,
        name: &str,
        contents: Body,
        length: u64,
    ) -> Result<(), ApiError> {
        let url = release
            .upload_url
            .split_once('{')
            .map_or(release.upload_url.as_str(), |(url, _)| url);
        let request = self
            .http
            .post(url)
            .query(&[("name", name)])
            .header(CONTENT_TYPE, "application/zip")
            .header(CONTENT_LENGTH, length)
            .body(contents);
        self.written(request, url).await?;

        Ok(())
    }

    pub async fn delete_asset(
        &self,
        owner: &str,
        repository: &str,
        asset: u64,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/repos/{owner}/{repository}/releases/assets/{asset}",
            self.base_url
        );
        self.written(self.http.delete(&url), &url).await?;

        Ok(())
    }

    async fn written(&self, request: RequestBuilder, url: &str) -> Result<Response, ApiError> {
        let request = self.authorized(request, "application/vnd.github+json");
        let response = send(request, url).await?;

        accepted(response, url, self.token.as_deref().unwrap_or_default()).await
    }

    fn authorized(&self, request: RequestBuilder, accept: &str) -> RequestBuilder {
        let request = request
            .header(ACCEPT, accept)
            .header("x-github-api-version", API_VERSION);
        match &self.token {
            Some(token) => request.header(AUTHORIZATION, format!("Bearer {token}")),
            None => request,
        }
    }

    pub async fn repository(
        &self,
        owner: &str,
        repository: &str,
    ) -> Result<Option<GitHubRepository>, ApiError> {
        let url = format!("{}/repos/{owner}/{repository}", self.base_url);

        self.get(url, &[]).await
    }

    /// As it is written in the repository.
    pub async fn readme(&self, owner: &str, repository: &str) -> Result<Option<String>, ApiError> {
        let url = format!("{}/repos/{owner}/{repository}/readme", self.base_url);
        let Some(response) = self
            .answer(&url, &[], "application/vnd.github.raw+json")
            .await?
        else {
            return Ok(None);
        };

        read_text(response, &url).await.map(Some)
    }

    pub async fn search_repositories(
        &self,
        text: &str,
        limit: u32,
    ) -> Result<Vec<GitHubRepository>, ApiError> {
        let url = format!("{}/search/repositories", self.base_url);
        let limit = limit.to_string();
        let found: Option<RepositorySearch> =
            self.get(url, &[("q", text), ("per_page", &limit)]).await?;

        Ok(found.map(|found| found.items).unwrap_or_default())
    }

    async fn release(&self, url: String) -> Result<Option<GitHubRelease>, ApiError> {
        self.get(url, &[]).await
    }

    async fn get<T: DeserializeOwned>(
        &self,
        url: String,
        query: &[(&str, &str)],
    ) -> Result<Option<T>, ApiError> {
        match self
            .answer(&url, query, "application/vnd.github+json")
            .await?
        {
            Some(response) => read_json(response, &url).await.map(Some),
            None => Ok(None),
        }
    }

    async fn answer(
        &self,
        url: &str,
        query: &[(&str, &str)],
        accept: &str,
    ) -> Result<Option<Response>, ApiError> {
        let request = self.authorized(self.http.get(url).query(query), accept);
        let response = send(request, url).await?;
        let status = response.status();
        let out_of_requests = response
            .headers()
            .get("x-ratelimit-remaining")
            .is_some_and(|remaining| remaining == "0");

        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }

        if status == StatusCode::TOO_MANY_REQUESTS
            || (status == StatusCode::FORBIDDEN && out_of_requests)
        {
            let help = self
                .token
                .is_none()
                .then(|| "Set `GITHUB_TOKEN` to be allowed more requests an hour.".to_owned());

            return Err(ApiError::RateLimited {
                url: url.to_owned(),
                help,
            });
        }

        successful(response, url).map(Some)
    }
}
