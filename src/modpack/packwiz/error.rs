use miette::Diagnostic;
use thiserror::Error;

use crate::core::{
    checksum::ChecksumMismatch,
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

impl From<LocationError> for PackwizError {
    fn from(error: LocationError) -> Self {
        Self::Location(Box::new(error))
    }
}
