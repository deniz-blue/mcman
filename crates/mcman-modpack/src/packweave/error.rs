use std::fmt::Display;

use mcman_io::{
    checksum::{ChecksumMismatch, ChecksumsError},
    location::{Location, LocationError},
    relative_path::{RelativePath, RelativePathError},
};
use miette::Diagnostic;
use thiserror::Error;

use crate::ConflictingFiles;

#[derive(Debug, Error, Diagnostic)]
pub enum PackweaveError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Location(#[from] Box<LocationError>),

    #[error("`{location}` is not a packweave file")]
    #[diagnostic(code(mcman::packweave_json))]
    Json {
        location: Location,
        #[source]
        source: serde_json::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Checksum(#[from] ChecksumMismatch),

    #[error("`{file}` lists an invalid checksum")]
    #[diagnostic(code(mcman::packweave_checksums))]
    InvalidChecksums {
        file: String,
        #[source]
        #[diagnostic_source]
        source: ChecksumsError,
    },

    #[error("`{path}` has no download for its preferred source")]
    #[diagnostic(
        code(mcman::packweave_no_download),
        help("Open the pack in packweave so it fills in `downloadUrl` and `filename`.")
    )]
    NoDownload { path: RelativePath },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Path(#[from] RelativePathError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Conflict(#[from] ConflictingFiles),

    #[error("could not write `{path}`")]
    #[diagnostic(code(mcman::packweave_write))]
    Serialize {
        path: RelativePath,
        #[source]
        source: serde_json::Error,
    },
}

impl PackweaveError {
    pub fn invalid_checksums(file: &impl Display) -> impl FnOnce(ChecksumsError) -> Self {
        let file = file.to_string();
        move |source| Self::InvalidChecksums { file, source }
    }
}

impl From<LocationError> for PackweaveError {
    fn from(error: LocationError) -> Self {
        Self::Location(Box::new(error))
    }
}
