use std::path::{Path, PathBuf};

use tempfile::{NamedTempFile, TempDir};

mod error;
mod key;
mod lock;
mod object;
mod paths;
mod record;
mod writer;

pub use error::StoreError;
pub use key::{ObjectKey, PackageId};
pub use object::{ObjectFile, StoredObject};
pub use writer::ObjectWriter;

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, ChecksumHasher, Checksums},
        fs::{
            create_directory, make_executable, make_read_only, metadata_if_exists, move_file,
            read_file, reflink_or_copy, ChunkReader, FsError,
        },
    },
    store::lock::StoreLock,
};

#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    _held: StoreLock,
}

impl Store {
    pub async fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();

        match Self::open_exclusive(&path).await {
            Ok(cleared) => drop(cleared),
            Err(StoreError::InUse { .. }) => {}
            Err(error) => return Err(error),
        }

        Ok(Self {
            _held: StoreLock::shared(&path).await?,
            path,
        })
    }

    pub async fn open_exclusive(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        create_store_layout(&path).await?;

        let store = Self {
            _held: StoreLock::try_exclusive(&path)?,
            path,
        };
        store.clear_tmp().await?;

        Ok(store)
    }

    pub fn http_cache_path(&self) -> PathBuf {
        paths::http(&self.path)
    }

    pub fn log_path(&self, id: &PackageId) -> PathBuf {
        paths::logs(&self.path).join(format!("{id}.log"))
    }

    pub fn object_path(&self, key: &ObjectKey) -> PathBuf {
        paths::object(&self.path, key)
    }

    pub async fn object_exists(&self, key: &ObjectKey) -> Result<bool, StoreError> {
        let path = self.object_path(key);
        let exists = tokio::fs::try_exists(&path)
            .await
            .map_err(FsError::wrap("could not read", path))?;

        Ok(exists)
    }

    pub async fn put(&self, file: &Path) -> Result<StoredObject, StoreError> {
        let mut reader = ChunkReader::open(file).await?;
        let mut object = self.write_object().await?;

        while let Some(chunk) = reader.next_chunk().await? {
            object.write(chunk).await?;
        }

        object.finish().await
    }

    pub async fn put_bytes(&self, bytes: &[u8]) -> Result<StoredObject, StoreError> {
        let mut object = self.write_object().await?;
        object.write(bytes).await?;
        object.finish().await
    }

    pub async fn read_object(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        Ok(read_file(&self.object_path(key)).await?)
    }

    pub async fn digest_object(
        &self,
        key: &ObjectKey,
        algorithm: ChecksumAlgorithm,
    ) -> Result<String, StoreError> {
        Ok(algorithm.digest_file(&self.object_path(key)).await?)
    }

    pub async fn checksum_object<const N: usize>(
        &self,
        key: &ObjectKey,
        algorithms: [ChecksumAlgorithm; N],
    ) -> Result<Checksums, StoreError> {
        Ok(ChecksumHasher::new(algorithms)
            .digest_file(&self.object_path(key))
            .await?)
    }

    pub async fn copy_object(&self, key: &ObjectKey, destination: &Path) -> Result<(), StoreError> {
        Ok(reflink_or_copy(&self.object_path(key), destination).await?)
    }

    pub async fn copy_file(&self, file: &ObjectFile, destination: &Path) -> Result<(), StoreError> {
        self.copy_object(&file.object.key, destination).await?;

        if file.executable {
            make_executable(destination).await?;
        }

        Ok(())
    }

    pub fn tmp(&self) -> Result<TempDir, StoreError> {
        let root = paths::tmp(&self.path);
        let directory = TempDir::new_in(&root)
            .map_err(FsError::wrap("could not create a directory in", root))?;

        Ok(directory)
    }

    fn tmp_file(&self) -> Result<NamedTempFile, StoreError> {
        let root = paths::tmp(&self.path);
        let file = NamedTempFile::new_in(&root)
            .map_err(FsError::wrap("could not create a file in", root))?;

        Ok(file)
    }

    async fn clear_tmp(&self) -> Result<(), StoreError> {
        let root = paths::tmp(&self.path);
        let mut entries = tokio::fs::read_dir(&root)
            .await
            .map_err(FsError::wrap("could not read", &root))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(FsError::wrap("could not read", &root))?
        {
            let path = entry.path();
            let removed = if entry
                .file_type()
                .await
                .map_err(FsError::wrap("could not read", &path))?
                .is_dir()
            {
                tokio::fs::remove_dir_all(&path).await
            } else {
                tokio::fs::remove_file(&path).await
            };
            removed.map_err(FsError::wrap("could not remove", path))?;
        }

        Ok(())
    }

    async fn adopt(&self, file: &Path, key: &ObjectKey) -> Result<(), StoreError> {
        if self.object_exists(key).await? {
            return Ok(());
        }

        make_read_only(file).await?;

        Ok(move_file(file, &self.object_path(key)).await?)
    }
}

async fn create_store_layout(store: &Path) -> Result<(), StoreError> {
    if let Some(found) = metadata_if_exists(store).await? {
        if !found.is_dir() {
            return Err(StoreError::NotADirectory {
                path: store.to_owned(),
            });
        }
    }

    for directory in [
        paths::objects(store),
        paths::tmp(store),
        paths::packages(store),
    ] {
        create_directory(&directory).await?;
    }

    Ok(())
}
