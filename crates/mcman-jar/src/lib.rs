//! What a mod or plugin jar says about itself, for every loader it supports.

mod loaders;
mod syntax;

use std::io::{self, Read, Seek};

use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;
use zip::{result::ZipError, ZipArchive};

pub use loaders::Loader;
pub use syntax::SyntaxError;

const MAX_FILE_BYTES: u64 = 1 << 20;
const MANIFEST: &str = "META-INF/MANIFEST.MF";

#[derive(Debug, Error, Diagnostic)]
pub enum JarError {
    #[error("this is not a jar")]
    #[diagnostic(code(mcman::jar_archive))]
    Archive(#[from] ZipError),

    #[error("cannot read the jar")]
    #[diagnostic(code(mcman::jar_read))]
    Read(#[from] io::Error),
}

#[derive(Debug, Error, Diagnostic)]
#[error("cannot read `{path}` in the jar")]
#[diagnostic(code(mcman::jar_metadata))]
pub struct UnreadableMetadata {
    pub path: &'static str,
    #[source]
    pub source: SyntaxError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    Required,
    Optional,
    Discouraged,
    Incompatible,
}

impl DependencyKind {
    const fn required_if(is_required: bool) -> Self {
        if is_required {
            Self::Required
        } else {
            Self::Optional
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub id: String,
    pub kind: DependencyKind,
    /// Ranges as the loader writes them. Any one of them is enough, and none means every version.
    pub version_ranges: Vec<String>,
    pub side: Side,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredMod {
    pub loader: Loader,
    /// Plugins for Bukkit, Paper and BungeeCord are told apart by their name.
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub provides: Vec<String>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Default)]
pub struct JarMetadata {
    pub mods: Vec<DeclaredMod>,
    pub unreadable: Vec<UnreadableMetadata>,
}

impl JarMetadata {
    pub fn read(jar: impl Read + Seek) -> Result<Self, JarError> {
        let mut jar = ZipArchive::new(jar)?;
        let manifest = read_text(&mut jar, MANIFEST)?;
        let jar_version = manifest.as_deref().and_then(implementation_version);
        let mut metadata = Self::default();

        for (path, read_mods) in loaders::METADATA_FILES {
            let Some(text) = read_text(&mut jar, path)? else {
                continue;
            };
            match read_mods(&text, jar_version) {
                Ok(mods) => metadata.mods.extend(mods),
                Err(source) => metadata
                    .unreadable
                    .push(UnreadableMetadata { path, source }),
            }
        }

        Ok(metadata)
    }
}

fn implementation_version(manifest: &str) -> Option<&str> {
    let mut lines = manifest.lines();
    let version = lines.find_map(|line| line.strip_prefix("Implementation-Version:"))?;

    Some(version.trim())
}

fn read_text(
    jar: &mut ZipArchive<impl Read + Seek>,
    path: &str,
) -> Result<Option<String>, JarError> {
    let file = match jar.by_name(path) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);

    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
}
