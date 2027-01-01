//! What a mod or plugin jar says about itself, for every loader it supports.

mod entry_points;
mod loaders;
mod syntax;

use std::io::{self, Cursor, Read, Seek};

use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;
use zip::{result::ZipError, ZipArchive};

pub use loaders::{Loader, MetadataFile};
pub use syntax::SyntaxError;

const MAX_FILE_BYTES: u64 = 1 << 20;
const DEEPEST_NESTING: u32 = 8;
const MANIFEST: &str = "META-INF/MANIFEST.MF";
const JARJAR: &str = "META-INF/jarjar/metadata.json";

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
#[strum(ascii_case_insensitive)]
pub enum DependencyKind {
    Required,
    Optional,
    #[strum(disabled)]
    Suggested,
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
pub enum VersionRange {
    Written(String),
    AnyOf(Vec<VersionRange>),
    AllOf(Vec<VersionRange>),
}

impl VersionRange {
    pub const fn every_version() -> Self {
        Self::AnyOf(Vec::new())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedMod {
    pub id: String,
    pub versions: VersionRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub any_of: Vec<WantedMod>,
    pub kind: DependencyKind,
    pub side: Side,
    pub unless: Vec<String>,
    pub met_by_disabled_mods: bool,
}

impl Dependency {
    fn on(id: String, kind: DependencyKind, versions: VersionRange) -> Self {
        Self {
            any_of: vec![WantedMod { id, versions }],
            kind,
            side: Side::Both,
            unless: Vec::new(),
            met_by_disabled_mods: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvidedMod {
    pub id: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredMod {
    pub loader: Loader,
    /// Plugins for Bukkit, Paper and BungeeCord are told apart by their name.
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub provides: Vec<ProvidedMod>,
    pub dependencies: Vec<Dependency>,
    pub runs_on: Side,
    pub api_version: Option<String>,
}

impl DeclaredMod {
    fn drop_unfilled_placeholders(&mut self) {
        let is_unfilled = |version: &mut String| version.starts_with("${");
        self.version.take_if(is_unfilled);
        for provided in &mut self.provides {
            provided.version.take_if(is_unfilled);
        }
    }
}

#[derive(Debug, Default)]
pub struct Declared {
    pub mods: Vec<DeclaredMod>,
    pub nested_jars: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nesting {
    Fabric,
    Quilt,
    JarJar,
}

#[derive(Debug, Default)]
pub struct JarMetadata {
    pub files: Vec<(MetadataFile, Vec<DeclaredMod>)>,
    pub nested: Vec<(Nesting, JarMetadata)>,
    pub is_library: bool,
    pub unreadable: Vec<UnreadableMetadata>,
}

impl JarMetadata {
    pub fn read(jar: impl Read + Seek) -> Result<Self, JarError> {
        Self::read_at_depth(&mut ZipArchive::new(jar)?, 0)
    }

    pub fn mods(&self) -> impl Iterator<Item = &DeclaredMod> + Clone {
        self.files.iter().flat_map(|(_, mods)| mods)
    }

    fn read_at_depth(jar: &mut ZipArchive<impl Read + Seek>, depth: u32) -> Result<Self, JarError> {
        let manifest = read_text(jar, MANIFEST)?.unwrap_or_default();
        let jar_version = manifest_value(&manifest, "Implementation-Version");
        let mut metadata = Self {
            is_library: manifest_value(&manifest, "FMLModType").is_some()
                || jar.file_names().any(|name| {
                    name.starts_with("META-INF/services/net.neoforged")
                        || name.starts_with("META-INF/services/net.minecraftforge")
                }),
            ..Self::default()
        };
        let mut nested: Vec<(Nesting, String)> = Vec::new();

        for file in MetadataFile::ALL {
            let Some(text) = read_text(jar, file.path())? else {
                continue;
            };
            let declared = file
                .read(&text, jar_version.as_deref())
                .unwrap_or_else(|source| {
                    metadata.unreadable.push(UnreadableMetadata {
                        path: file.path(),
                        source,
                    });
                    Declared::default()
                });
            let listed_by = match file {
                MetadataFile::QuiltModJson => Nesting::Quilt,
                _ => Nesting::Fabric,
            };
            let listed = declared.nested_jars.into_iter();
            nested.extend(listed.map(|path| (listed_by, path)));
            metadata.files.push((file, declared.mods));
        }

        if let Some(listed) = read_text(jar, JARJAR)? {
            match jarjar_paths(&listed) {
                Ok(paths) => nested.extend(paths.into_iter().map(|path| (Nesting::JarJar, path))),
                Err(source) => metadata.unreadable.push(UnreadableMetadata {
                    path: JARJAR,
                    source,
                }),
            }
        }

        if depth == 0 {
            metadata.read_neoforge_side(jar);
        }

        if depth < DEEPEST_NESTING {
            for (nesting, path) in nested {
                let Some(contents) = read_bytes(jar, path.trim_start_matches('/'))? else {
                    continue;
                };
                let Ok(mut inner) = ZipArchive::new(Cursor::new(contents)) else {
                    continue;
                };
                let inner = Self::read_at_depth(&mut inner, depth + 1)?;
                metadata.nested.push((nesting, inner));
            }
        }

        Ok(metadata)
    }

    fn read_neoforge_side(&mut self, jar: &mut ZipArchive<impl Read + Seek>) {
        let mut undecided = self
            .files
            .iter_mut()
            .filter(|(file, _)| *file == MetadataFile::NeoForgeModsToml)
            .flat_map(|(_, mods)| mods)
            .filter(|declared| declared.runs_on == Side::Both)
            .peekable();
        if undecided.peek().is_none() {
            return;
        }
        let side = entry_points::side(jar);

        for declared in undecided {
            declared.runs_on = side;
        }
    }
}

fn jarjar_paths(text: &str) -> Result<Vec<String>, SyntaxError> {
    #[derive(serde::Deserialize)]
    struct NestedJarList {
        jars: Vec<Contained>,
    }
    #[derive(serde::Deserialize)]
    struct Contained {
        path: String,
    }

    let listed: NestedJarList = syntax::json(text)?;

    Ok(listed.jars.into_iter().map(|jar| jar.path).collect())
}

fn manifest_value(manifest: &str, key: &str) -> Option<String> {
    let unwrapped = manifest.replace("\r\n", "\n").replace("\n ", "");

    unwrapped
        .lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let value = line.strip_prefix(key)?.strip_prefix(':')?;

            Some(value.trim().to_owned())
        })
}

fn read_bytes(
    jar: &mut ZipArchive<impl Read + Seek>,
    path: &str,
) -> Result<Option<Vec<u8>>, JarError> {
    let mut file = match jar.by_name(path) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;

    Ok(Some(bytes))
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
