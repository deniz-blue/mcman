use std::{
    collections::BTreeMap,
    io::{Read, Seek},
};

use mcman_io::relative_path::RelativePath;
use zip::{result::ZipError, ZipArchive};

use crate::curseforge::{
    error::CurseForgePackError,
    manifest::{CurseForgeManifest, CurseForgeManifestType, MANIFEST_NAME, MANIFEST_VERSION},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurseForgeOverrideEntry {
    pub name: RelativePath,
    pub path: RelativePath,
}

pub struct CurseForgeReader<R: Read + Seek> {
    pub manifest: CurseForgeManifest,
    archive: ZipArchive<R>,
}

impl<R: Read + Seek> CurseForgeReader<R> {
    pub fn open(reader: R) -> Result<Self, CurseForgePackError> {
        let mut archive = ZipArchive::new(reader)?;
        let manifest: CurseForgeManifest = {
            let entry = archive
                .by_name(MANIFEST_NAME)
                .map_err(|error| match error {
                    ZipError::FileNotFound => CurseForgePackError::NoManifest,
                    error => CurseForgePackError::Zip(error),
                })?;
            serde_json::from_reader(entry).map_err(CurseForgePackError::ReadManifest)?
        };

        if let CurseForgeManifestType::Other(kind) = manifest.manifest_type {
            return Err(CurseForgePackError::NotAModpack { kind });
        }

        if manifest.manifest_version != MANIFEST_VERSION {
            return Err(CurseForgePackError::UnsupportedManifest {
                version: manifest.manifest_version,
            });
        }

        Ok(Self { manifest, archive })
    }

    pub fn loader_versions(&self) -> BTreeMap<String, String> {
        self.manifest.loader_versions()
    }

    pub fn override_entries(
        &mut self,
    ) -> Result<Vec<CurseForgeOverrideEntry>, CurseForgePackError> {
        let overrides = RelativePath::parse(&self.manifest.overrides)?;
        let folder = if overrides.is_root() {
            String::new()
        } else {
            format!("{overrides}/")
        };
        let mut entries = Vec::new();

        for index in 0..self.archive.len() {
            let entry = self.archive.by_index(index)?;
            let Some(path) = entry.name().strip_prefix(&folder) else {
                continue;
            };
            if entry.is_dir() || path == MANIFEST_NAME && overrides.is_root() {
                continue;
            }

            entries.push(CurseForgeOverrideEntry {
                name: RelativePath::parse(entry.name())?,
                path: RelativePath::parse(path)?,
            });
        }

        Ok(entries)
    }
}
