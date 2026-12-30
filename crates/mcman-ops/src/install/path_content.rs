use std::path::Path;

use mcman_io::{
    file_stamp::FileStamp,
    fs::{is_executable, metadata_if_exists, FsError},
};
use mcman_store::ObjectKey;
use miette::Result;

use crate::install::seen_files::SeenFile;
use mcman_resolve::package_cache::object_file::ObjectFile;

#[derive(Debug, PartialEq, Eq)]
pub enum PathContent {
    Missing,
    File { key: ObjectKey, executable: bool },
    NotAFile,
}

impl PathContent {
    pub async fn read(path: &Path) -> Result<Self> {
        let (content, _) = Self::read_since(path, None).await?;

        Ok(content)
    }

    pub async fn read_since(
        path: &Path,
        seen: Option<&SeenFile>,
    ) -> Result<(Self, Option<SeenFile>)> {
        let Some(found) = metadata_if_exists(path).await? else {
            return Ok((Self::Missing, None));
        };

        if !found.is_file() {
            return Ok((Self::NotAFile, None));
        }

        let stamp = FileStamp::of(&found).map_err(FsError::wrap("could not read", path))?;
        let key = match seen {
            Some(seen) if seen.stamp == stamp => seen.key.clone(),
            _ => ObjectKey::of_file(path).await?,
        };
        let content = Self::File {
            key: key.clone(),
            executable: is_executable(&found),
        };

        Ok((content, Some(SeenFile { stamp, key })))
    }

    pub fn holds(&self, wanted: &ObjectKey) -> bool {
        matches!(self, Self::File { key, .. } if key == wanted)
    }

    pub fn is_installed(&self, file: &ObjectFile) -> bool {
        matches!(self, Self::File { key, executable } if *key == file.object.key && *executable == file.executable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_file_is_hashed_again_only_when_it_looks_different() {
        let folder = tempfile::TempDir::new().expect("a temp dir");
        let path = folder.path().join("file");
        std::fs::write(&path, "one").expect("writes the file");
        let (_, seen) = PathContent::read_since(&path, None).await.expect("reads");
        let other = ObjectKey::default();
        let claimed = SeenFile {
            key: other.clone(),
            ..seen.expect("a file was seen")
        };
        let read = || async {
            let (content, _) = PathContent::read_since(&path, Some(&claimed))
                .await
                .expect("reads");
            content
        };

        assert!(read().await.holds(&other));
        std::fs::write(&path, "three").expect("writes the file");
        assert!(!read().await.holds(&other));
    }
}
