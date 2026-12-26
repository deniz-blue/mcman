use std::{io, path::PathBuf};

use mcman_io::{checksum::ChecksumMismatch, fs::FsError};
use miette::Diagnostic;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum StoreError {
    #[error("`{}` is not a directory", .path.display())]
    NotADirectory { path: PathBuf },

    #[error("`{}` is not a store", .path.display())]
    #[diagnostic(help("A store has a `lock` file, created the first time mcman uses it."))]
    NotAStore { path: PathBuf },

    #[error("the store at `{}` is in use", .path.display())]
    #[diagnostic(help("Another mcman is using the downloads: a build, `mcman edit`, or the one your editor runs. Close it and run this again."))]
    InUse { path: PathBuf },

    #[error("`{hex}` is not a blake3 hash")]
    NotAHash { hex: String },

    #[error("could not encode `{}`", .path.display())]
    EncodeRecord {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("could not write an object")]
    Write(#[source] io::Error),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Checksum(Box<ChecksumMismatch>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),
}
