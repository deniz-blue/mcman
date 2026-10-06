use std::path::Path;

use miette::Diagnostic;
use thiserror::Error;

use crate::core::{
    fs::{read_text_if_exists, FsError},
    kdl::{KdlParseError, KdlRead},
};

#[derive(Debug, Error, Diagnostic)]
pub enum KdlFileError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Read(#[from] FsError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Parse(#[from] KdlParseError),
}

pub async fn read_kdl_file_or_default<T: KdlRead + Default>(
    path: &Path,
) -> Result<T, KdlFileError> {
    match read_text_if_exists(path).await? {
        Some(text) => Ok(T::parse_from_str(&path.to_string_lossy(), &text)?),
        None => Ok(T::default()),
    }
}
