use std::path::{Path, PathBuf};

use miette::{NamedSource, Report, Result};

use crate::{
    core::{fs::read_text, kdl::KdlRead},
    flat::{self, FlatManifest},
    manifest::Manifest,
};

pub struct Project {
    pub manifest_path: PathBuf,
    pub source: NamedSource<String>,
    pub flat: FlatManifest,
}

impl Project {
    pub async fn load(manifest_path: PathBuf) -> Result<Project> {
        let text = read_text(&manifest_path).await?;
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
