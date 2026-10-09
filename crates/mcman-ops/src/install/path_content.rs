use std::path::Path;

use mcman_io::fs::{is_executable, metadata_if_exists};
use mcman_store::ObjectKey;
use miette::Result;

use crate::package_cache::ObjectFile;

#[derive(Debug, PartialEq, Eq)]
pub enum PathContent {
    Missing,
    File { key: ObjectKey, executable: bool },
    NotAFile,
}

impl PathContent {
    pub async fn read(path: &Path) -> Result<Self> {
        let Some(found) = metadata_if_exists(path).await? else {
            return Ok(Self::Missing);
        };

        if !found.is_file() {
            return Ok(Self::NotAFile);
        }

        Ok(Self::File {
            key: ObjectKey::of_file(path).await?,
            executable: is_executable(&found),
        })
    }

    pub fn holds(&self, wanted: &ObjectKey) -> bool {
        matches!(self, Self::File { key, .. } if key == wanted)
    }

    pub fn is_installed(&self, file: &ObjectFile) -> bool {
        matches!(self, Self::File { key, executable } if *key == file.object.key && *executable == file.executable)
    }
}
