use std::path::{Path, PathBuf};

use mcman_io::fs::read_text;
use mcman_kdl::KdlRead;
use mcman_model::{
    flat::{self, FlatManifest},
    manifest::Manifest,
};
use miette::{NamedSource, Report, Result};

mod build;
mod declared;
mod installer;
mod local_sources;
mod manifest_from_pack;
mod selection;
pub(crate) mod target_files;
mod update;

pub(crate) use build::exported_files;
pub use build::{build, BuiltTarget};
pub(crate) use declared::{declared_entries, DeclaredEntry, DeclaredSource};
pub(crate) use local_sources::{local_sources, path_read_by};
pub(crate) use manifest_from_pack::{in_directory, manifest_text, LOOSE_FILES_FOLDERS};
pub use manifest_from_pack::{manifest_from_pack, ManifestFromPack};
pub(crate) use selection::declared_target;
pub use selection::TargetSelection;
pub(crate) use update::{locked_as_declared, locked_target, resolve_lockfile};
pub use update::{update_lockfile, LockUpdate};

pub struct Project {
    pub manifest_path: PathBuf,
    pub source: NamedSource<String>,
    pub flat: FlatManifest,
}

impl Project {
    pub async fn load(manifest_path: PathBuf) -> Result<Project> {
        let text = read_text(&manifest_path).await?;

        Project::from_text(manifest_path, text)
    }

    pub fn from_text(manifest_path: PathBuf, text: String) -> Result<Project> {
        let name = manifest_path.to_string_lossy().into_owned();
        let manifest = Manifest::parse_from_str(&name, &text)?;
        let source = NamedSource::new(name, text).with_language("kdl");
        let flat = flat::from_manifest(&manifest)
            .map_err(|error| Report::new(error).with_source_code(source.clone()))?;

        Ok(Project {
            manifest_path,
            source,
            flat,
        })
    }

    pub fn directory(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(Path::new("."))
    }
}
