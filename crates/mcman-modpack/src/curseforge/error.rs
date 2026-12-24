use std::io;

use mcman_io::relative_path::RelativePathError;
use miette::Diagnostic;
use thiserror::Error;
use zip::result::ZipError;

use crate::curseforge::manifest::{MANIFEST_NAME, MANIFEST_VERSION};

#[derive(Debug, Error, Diagnostic)]
pub enum CurseForgePackError {
    #[error("the pack has no `{MANIFEST_NAME}`, so it is not a CurseForge modpack")]
    #[diagnostic(code(mcman::curseforge_no_manifest))]
    NoManifest,

    #[error("the pack's `{MANIFEST_NAME}` could not be read")]
    #[diagnostic(code(mcman::curseforge_read_manifest))]
    ReadManifest(#[source] serde_json::Error),

    #[error("the pack's `{MANIFEST_NAME}` could not be written")]
    #[diagnostic(code(mcman::curseforge_write_manifest))]
    WriteManifest(#[source] serde_json::Error),

    #[error("the pack is a `{kind}`, not a Minecraft modpack")]
    #[diagnostic(code(mcman::curseforge_not_a_modpack))]
    NotAModpack { kind: String },

    #[error("the pack uses manifest version {version}, only {MANIFEST_VERSION} is supported")]
    #[diagnostic(code(mcman::curseforge_manifest_version))]
    UnsupportedManifest { version: u32 },

    #[error("could not write `{name}` into the pack")]
    #[diagnostic(code(mcman::curseforge_write))]
    Write {
        name: String,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Path(#[from] RelativePathError),

    #[error(transparent)]
    #[diagnostic(code(mcman::curseforge_zip))]
    Zip(#[from] ZipError),
}
