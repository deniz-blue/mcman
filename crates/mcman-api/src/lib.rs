use mcman_io::checksum::{ChecksumMismatch, ChecksumsError};
use miette::Diagnostic;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use reqwest::StatusCode;
use thiserror::Error;

#[macro_use]
mod service;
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
}
