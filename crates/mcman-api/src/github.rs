use percent_encoding::utf8_percent_encode;
use reqwest::StatusCode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{read_json, ApiError, PATH_SEGMENT};

pub const GITHUB_API: &str = "https://api.github.com";

const API_VERSION: &str = "2022-11-28";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub assets: Vec<GitHubAsset>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// `sha256:<hex>`, absent on uploads from before GitHub recorded it.
    pub digest: Option<String>,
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

    /// The newest release that is neither a draft nor a pre-release.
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

    async fn release(&self, url: String) -> Result<Option<GitHubRelease>, ApiError> {
        let mut request = self
            .http
            .get(&url)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", API_VERSION);
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }

        let response = request.send().await.map_err(|source| ApiError::Request {
            url: url.clone(),
            source,
        })?;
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

            return Err(ApiError::RateLimited { url, help });
        }

        let response = response
            .error_for_status()
            .map_err(|source| ApiError::Request {
                url: url.clone(),
                source: source.into(),
            })?;

        read_json(response, &url).await.map(Some)
    }
}
