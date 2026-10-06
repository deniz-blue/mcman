use std::fmt::Display;

use miette::Diagnostic;
use thiserror::Error;

use crate::core::{
    checksum::{ChecksumMismatch, ChecksumsError},
    location::LocationError,
    relative_path::{RelativePath, RelativePathError},
};

#[derive(Debug, Error, Diagnostic)]
pub enum PackwizError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Location(#[from] Box<LocationError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Checksum(#[from] ChecksumMismatch),

    #[error("`{file}` lists an invalid checksum")]
    #[diagnostic(code(mcman::packwiz_checksums))]
    InvalidChecksums {
        file: String,
        #[source]
        #[diagnostic_source]
        source: ChecksumsError,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Path(#[from] RelativePathError),

    #[error("could not write `{path}`")]
    #[diagnostic(code(mcman::packwiz_write))]
    Serialize {
        path: RelativePath,
        #[source]
        source: toml::ser::Error,
    },
}

impl PackwizError {
    pub fn invalid_checksums(file: &impl Display) -> impl FnOnce(ChecksumsError) -> Self {
        let file = file.to_string();
        move |source| Self::InvalidChecksums { file, source }
    }
}

impl From<LocationError> for PackwizError {
    fn from(error: LocationError) -> Self {
        Self::Location(Box::new(error))
    }
}
