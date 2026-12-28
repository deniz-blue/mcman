use bytes::Bytes;
use mcman_io::{
    checksum::{ChecksumMismatch, ChecksumsError},
    download::FileDownloadError,
};
use miette::Diagnostic;
use neoforge::NeoForgeInstallerError;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use reqwest::{Response, StatusCode};
use reqwest_middleware::{ClientWithMiddleware, RequestBuilder};
use serde::{de::DeserializeOwned, Serialize};
use thiserror::Error;

pub mod buildtools;
pub mod curseforge;
pub mod curseforge_upload;
pub mod fabric;
pub mod forge;
pub mod github;
pub mod hangar;
pub mod jenkins;
pub mod maven;
mod maven_coordinate;
pub mod modrinth;
pub mod mojang;
pub mod neoforge;
pub mod papermc;
pub mod quilt;
pub mod spiget;

const NO_QUERY: &[(&str, &str)] = &[];
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'.').remove(b'-').remove(b'_');

#[derive(Debug, Error, Diagnostic)]
pub enum ApiError {
    #[error("could not fetch `{url}`")]
    #[diagnostic(code(mcman::api_request))]
    Request {
        url: String,
        #[source]
        source: reqwest_middleware::Error,
    },

    #[error("`{url}` did not return the expected JSON")]
    #[diagnostic(code(mcman::api_json))]
    Json {
        url: String,
        #[source]
        source: reqwest::Error,
    },

    #[error("`{url}` is not the expected JSON")]
    #[diagnostic(code(mcman::api_invalid_json))]
    InvalidJson {
        url: String,
        #[source]
        source: serde_json::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    ChecksumMismatch(Box<ChecksumMismatch>),

    #[error("`{url}` answered {status}: {answer}")]
    #[diagnostic(code(mcman::api_refused))]
    Refused {
        url: String,
        status: StatusCode,
        answer: String,
    },

    #[error("`{url}` will not answer more requests for now")]
    #[diagnostic(code(mcman::api_rate_limited))]
    RateLimited {
        url: String,
        #[help]
        help: Option<String>,
    },

    #[error("`{url}` did not return the expected XML")]
    #[diagnostic(code(mcman::api_xml))]
    Xml {
        url: String,
        #[source]
        source: roxmltree::Error,
    },

    #[error("`{url}` has no `{element}`")]
    #[diagnostic(code(mcman::api_xml_element))]
    MissingElement { url: String, element: &'static str },

    #[error("`{url}` lists an invalid checksum")]
    #[diagnostic(code(mcman::api_checksum))]
    InvalidChecksum {
        url: String,
        #[source]
        source: ChecksumsError,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Download(#[from] FileDownloadError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    NeoForgeInstaller(#[from] NeoForgeInstallerError),
}

async fn get_json<T: DeserializeOwned>(
    http: &ClientWithMiddleware,
    url: &str,
    query: &(impl Serialize + ?Sized),
) -> Result<T, ApiError> {
    let response = get(http, url, query).await?;
    read_json(response, url).await
}

async fn post_json<T: DeserializeOwned>(
    http: &ClientWithMiddleware,
    url: &str,
    body: &(impl Serialize + ?Sized),
) -> Result<T, ApiError> {
    let response = send_successfully(http.post(url).json(body), url).await?;

    read_json(response, url).await
}

async fn get_json_if_found<T: DeserializeOwned>(
    http: &ClientWithMiddleware,
    url: &str,
    query: &(impl Serialize + ?Sized),
) -> Result<Option<T>, ApiError> {
    read_json_if_found(http.get(url).query(query), url).await
}

async fn read_json_if_found<T: DeserializeOwned>(
    request: RequestBuilder,
    url: &str,
) -> Result<Option<T>, ApiError> {
    match send_if_found(request, url).await? {
        Some(response) => read_json(response, url).await.map(Some),
        None => Ok(None),
    }
}

async fn get_text_if_found(
    http: &ClientWithMiddleware,
    url: &str,
) -> Result<Option<String>, ApiError> {
    match send_if_found(http.get(url), url).await? {
        Some(response) => read_text(response, url).await.map(Some),
        None => Ok(None),
    }
}

async fn get_text(http: &ClientWithMiddleware, url: &str) -> Result<String, ApiError> {
    read_text(get(http, url, NO_QUERY).await?, url).await
}

async fn read_text(response: Response, url: &str) -> Result<String, ApiError> {
    response
        .text()
        .await
        .map_err(|source| request_failed(url, source))
}

async fn get_bytes(http: &ClientWithMiddleware, url: &str) -> Result<Bytes, ApiError> {
    let response = get(http, url, NO_QUERY).await?;

    response
        .bytes()
        .await
        .map_err(|source| request_failed(url, source))
}

async fn get(
    http: &ClientWithMiddleware,
    url: &str,
    query: &(impl Serialize + ?Sized),
) -> Result<Response, ApiError> {
    send_successfully(http.get(url).query(query), url).await
}

async fn send(request: RequestBuilder, url: &str) -> Result<Response, ApiError> {
    request
        .send()
        .await
        .map_err(|source| request_failed(url, source))
}

fn successful(response: Response, url: &str) -> Result<Response, ApiError> {
    response
        .error_for_status()
        .map_err(|source| request_failed(url, source))
}

async fn send_successfully(request: RequestBuilder, url: &str) -> Result<Response, ApiError> {
    successful(send(request, url).await?, url)
}

async fn send_if_found(request: RequestBuilder, url: &str) -> Result<Option<Response>, ApiError> {
    let response = send(request, url).await?;
    match response.status() {
        StatusCode::NOT_FOUND => Ok(None),
        _ => successful(response, url).map(Some),
    }
}

async fn accepted(response: Response, url: &str, secret: &str) -> Result<Response, ApiError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let answer = response.text().await.unwrap_or_default();
    let answer = match secret.is_empty() {
        true => answer,
        false => answer.replace(secret, "…"),
    };

    Err(ApiError::Refused {
        url: url.to_owned(),
        status,
        answer: answer.chars().take(500).collect(),
    })
}

fn request_failed(url: &str, source: impl Into<reqwest_middleware::Error>) -> ApiError {
    ApiError::Request {
        url: url.to_owned(),
        source: source.into(),
    }
}

async fn read_json<T: DeserializeOwned>(response: Response, url: &str) -> Result<T, ApiError> {
    response.json().await.map_err(|source| ApiError::Json {
        url: url.to_owned(),
        source,
    })
}
