use std::path::PathBuf;

use mcman_io::fs::FsError;
use miette::Diagnostic;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum StoreError {
    #[error("`{}` is not a directory", .path.display())]
    NotADirectory { path: PathBuf },

    #[error("the store at `{}` is in use", .path.display())]
    #[diagnostic(help("Another mcman is building. Wait for it to finish, or run this later."))]
    InUse { path: PathBuf },

    #[error("`{hex}` is not a blake3 hash")]
    NotAHash { hex: String },

    #[error("could not encode `{}`", .path.display())]
    EncodeRecord {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),
}
