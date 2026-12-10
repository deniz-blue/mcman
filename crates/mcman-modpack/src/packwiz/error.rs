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
pub enum PackwizError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Location(#[from] Box<LocationError>),

    #[error("`{location}` is not valid TOML")]
    #[diagnostic(code(mcman::packwiz_toml))]
    Toml {
        location: Location,
        #[source]
        source: Box<toml::de::Error>,
    },

    #[error("`{location}` is not valid UTF-8")]
    #[diagnostic(code(mcman::packwiz_utf8))]
    Utf8 {
        location: Location,
        #[source]
        source: std::str::Utf8Error,
    },

    #[error("cannot read `{name}`: `{location}` has download mode `{mode}`")]
    #[diagnostic(
        code(mcman::packwiz_download_mode),
        help("mcman only reads metafiles with a download `url`, so CurseForge ones are not supported yet. Replace it in the pack with one added from Modrinth or by url.")
    )]
    UnsupportedDownloadMode {
        location: String,
        name: String,
        mode: String,
    },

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

    #[error(transparent)]
    #[diagnostic(transparent)]
    Conflict(#[from] ConflictingFiles),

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
