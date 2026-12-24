use bytes::Bytes;
use mcman_io::{
    checksum::{ChecksumMismatch, ChecksumsError},
    download::FileDownloadError,
};
use miette::Diagnostic;
use neoforge::NeoForgeInstallerError;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use reqwest::{Response, StatusCode};
use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Serialize};
use thiserror::Error;

pub mod buildtools;
pub mod curseforge;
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
    let response = http
        .post(url)
        .json(body)
        .send()
        .await
        .and_then(|response| Ok(response.error_for_status()?))
        .map_err(|source| ApiError::Request {
            url: url.to_owned(),
            source,
        })?;

    read_json(response, url).await
}

async fn get_json_if_found<T: DeserializeOwned>(
    http: &ClientWithMiddleware,
    url: &str,
    query: &(impl Serialize + ?Sized),
) -> Result<Option<T>, ApiError> {
    match get(http, url, query).await {
        Ok(response) => Ok(Some(read_json(response, url).await?)),
        Err(ApiError::Request { source, .. }) if source.status() == Some(StatusCode::NOT_FOUND) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

async fn get_text_if_found(
    http: &ClientWithMiddleware,
    url: &str,
) -> Result<Option<String>, ApiError> {
    match get_text(http, url).await {
        Ok(text) => Ok(Some(text)),
        Err(ApiError::Request { source, .. }) if source.status() == Some(StatusCode::NOT_FOUND) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

async fn get_text(http: &ClientWithMiddleware, url: &str) -> Result<String, ApiError> {
    let response = get(http, url, NO_QUERY).await?;

    response.text().await.map_err(|source| ApiError::Request {
        url: url.to_owned(),
        source: source.into(),
    })
}

async fn get_bytes(http: &ClientWithMiddleware, url: &str) -> Result<Bytes, ApiError> {
    let response = get(http, url, NO_QUERY).await?;

    response.bytes().await.map_err(|source| ApiError::Request {
        url: url.to_owned(),
        source: source.into(),
    })
}

async fn get(
    http: &ClientWithMiddleware,
    url: &str,
    query: &(impl Serialize + ?Sized),
) -> Result<Response, ApiError> {
    http.get(url)
        .query(query)
        .send()
        .await
        .and_then(|response| Ok(response.error_for_status()?))
        .map_err(|source| ApiError::Request {
            url: url.to_owned(),
            source,
        })
}

async fn read_json<T: DeserializeOwned>(response: Response, url: &str) -> Result<T, ApiError> {
    response.json().await.map_err(|source| ApiError::Json {
        url: url.to_owned(),
        source,
    })
}
