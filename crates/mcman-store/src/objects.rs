use std::path::{Path, PathBuf};

use mcman_io::{
    checksum::{ChecksumAlgorithm, ChecksumHasher, Checksums},
    fs::{make_read_only, move_file, read_file, reflink_or_copy, ChunkReader, FsError},
};
use tempfile::NamedTempFile;

use crate::{paths, ObjectKey, StoreError, StoredObject};

#[derive(Debug)]
pub struct ObjectStore {
    objects: PathBuf,
    tmp: PathBuf,
}

impl ObjectStore {
    pub(crate) fn new(store: &Path) -> Self {
        Self {
            objects: paths::objects(store),
            tmp: paths::tmp(store),
        }
    }

    pub async fn put(&self, file: &Path) -> Result<StoredObject, StoreError> {
        let mut reader = ChunkReader::open(file).await?;
        let mut object = self.write().await?;

        while let Some(chunk) = reader.next_chunk().await? {
            object.write(chunk).await?;
        }

        object.finish().await
    }

    pub async fn put_bytes(&self, bytes: &[u8]) -> Result<StoredObject, StoreError> {
        let mut object = self.write().await?;
        object.write(bytes).await?;
        object.finish().await
    }

    pub async fn exists(&self, key: &ObjectKey) -> Result<bool, StoreError> {
        let path = self.path(key);
        let exists = tokio::fs::try_exists(&path)
            .await
            .map_err(FsError::wrap("could not read", path))?;

        Ok(exists)
    }

    pub async fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        Ok(read_file(&self.path(key)).await?)
    }

    pub async fn copy(&self, key: &ObjectKey, destination: &Path) -> Result<(), StoreError> {
        Ok(reflink_or_copy(&self.path(key), destination).await?)
    }

    pub async fn checksum<const N: usize>(
        &self,
        key: &ObjectKey,
        algorithms: [ChecksumAlgorithm; N],
    ) -> Result<Checksums, StoreError> {
        Ok(ChecksumHasher::new(algorithms)
            .digest_file(&self.path(key))
            .await?)
    }

    pub(crate) fn tmp_file(&self) -> Result<NamedTempFile, StoreError> {
        let file = NamedTempFile::new_in(&self.tmp)
            .map_err(FsError::wrap("could not create a file in", &self.tmp))?;

        Ok(file)
    }

    pub(crate) async fn adopt(&self, file: &Path, key: &ObjectKey) -> Result<(), StoreError> {
        if self.exists(key).await? {
            return Ok(());
        }

        make_read_only(file).await?;

        Ok(move_file(file, &self.path(key)).await?)
    }

    fn path(&self, key: &ObjectKey) -> PathBuf {
        let hash = key.to_hex();
        self.objects.join(&hash[0..2]).join(hash)
    }
}
