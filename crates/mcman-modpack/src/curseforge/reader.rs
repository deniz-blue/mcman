use std::{
    collections::BTreeMap,
    io::{Read, Seek},
};

use mcman_io::relative_path::RelativePath;
use zip::{result::ZipError, ZipArchive};

use crate::curseforge::{
    error::CurseForgePackError,
    manifest::{CurseForgeManifest, MANIFEST_NAME, MANIFEST_TYPE, MANIFEST_VERSION},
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
    pub fn open(mut archive: ZipArchive<R>) -> Result<Self, CurseForgePackError> {
        let manifest: CurseForgeManifest = {
            let entry = archive
                .by_name(MANIFEST_NAME)
                .map_err(|error| match error {
                    ZipError::FileNotFound => CurseForgePackError::NoManifest,
                    error => CurseForgePackError::Zip(error),
                })?;
            serde_json::from_reader(entry).map_err(CurseForgePackError::ReadManifest)?
        };

        if manifest.manifest_type != MANIFEST_TYPE {
            return Err(CurseForgePackError::NotAModpack {
                kind: manifest.manifest_type,
            });
        }

        if manifest.manifest_version != MANIFEST_VERSION {
            return Err(CurseForgePackError::UnsupportedManifest {
                version: manifest.manifest_version,
            });
        }

        Ok(Self { manifest, archive })
    }

    pub fn loader_versions(&self) -> BTreeMap<String, String> {
        let loaders = self.manifest.minecraft.mod_loaders.iter();
        let loaders = loaders.filter_map(|loader| loader.id.split_once('-'));
        let minecraft = ("minecraft", self.manifest.minecraft.version.as_str());

        std::iter::once(minecraft)
            .chain(loaders)
            .map(|(name, version)| (name.to_owned(), version.to_owned()))
            .collect()
    }

    pub fn override_entries(
        &mut self,
    ) -> Result<Vec<CurseForgeOverrideEntry>, CurseForgePackError> {
        let folder = format!("{}/", self.manifest.overrides.trim_end_matches('/'));
        let mut entries = Vec::new();

        for index in 0..self.archive.len() {
            let entry = self.archive.by_index(index)?;
            let Some(path) = entry.name().strip_prefix(&folder) else {
                continue;
            };
            if entry.is_dir() {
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
