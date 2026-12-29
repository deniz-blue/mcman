use std::path::{Path, PathBuf};

use mcman_io::{
    checksum::{ChecksumAlgorithm, ChecksumHasher, Checksums},
    fs::{
        make_read_only, make_writable, metadata, metadata_if_exists, move_file,
        read_text_if_exists, reflink_or_copy, reflink_or_copy_new, write_atomically, FsError,
    },
};
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

use crate::{paths, ObjectKey, StoreError, StoredObject};

#[derive(Clone, Debug)]
pub struct ObjectStore {
    objects: PathBuf,
    checksums: PathBuf,
    tmp: PathBuf,
}

impl ObjectStore {
    pub(crate) fn new(store: &Path) -> Self {
        Self {
            objects: paths::objects(store),
            checksums: paths::checksums(store),
            tmp: paths::tmp(store),
        }
    }

    pub async fn put(&self, file: &Path) -> Result<StoredObject, StoreError> {
        let staged = self.tmp_file()?.into_temp_path();
        reflink_or_copy(file, &staged).await?;

        let key = ObjectKey::of_file(&staged).await?;
        let size = metadata(&staged).await?.len();
        self.adopt(&staged, &key).await?;

        Ok(StoredObject { key, size })
    }

    pub async fn put_bytes(&self, bytes: &[u8]) -> Result<StoredObject, StoreError> {
        let key = ObjectKey(blake3::hash(bytes));
        if self.exists(&key).await? {
            let size = bytes.len() as u64;
            return Ok(StoredObject { key, size });
        }

        let mut object = self.write()?;
        object.write_all(bytes).await.map_err(StoreError::Write)?;
        object.finish().await
    }

    pub async fn exists(&self, key: &ObjectKey) -> Result<bool, StoreError> {
        let path = self.path(key);
        Ok(metadata_if_exists(&path).await?.is_some())
    }

    pub fn open(&self, key: &ObjectKey) -> Result<std::fs::File, StoreError> {
        let path = self.path(key);
        let file = std::fs::File::open(&path).map_err(FsError::wrap("could not read", path))?;

        Ok(file)
    }

    pub async fn copy(&self, key: &ObjectKey, destination: &Path) -> Result<(), StoreError> {
        reflink_or_copy(&self.path(key), destination).await?;

        Ok(make_writable(destination).await?)
    }

    /// Fails when something is already at `destination`.
    pub async fn copy_new(&self, key: &ObjectKey, destination: &Path) -> Result<(), StoreError> {
        reflink_or_copy_new(&self.path(key), destination).await?;

        Ok(make_writable(destination).await?)
    }

    pub async fn find(&self, checksums: &Checksums) -> Result<Option<StoredObject>, StoreError> {
        let (algorithm, digest) = checksums.strongest();
        let Some(text) = read_text_if_exists(&self.checksum_path(algorithm, digest)).await? else {
            return Ok(None);
        };

        match serde_json::from_str::<StoredObject>(&text) {
            Ok(object) if self.exists(&object.key).await? => Ok(Some(object)),
            _ => Ok(None),
        }
    }

    pub async fn record_checksums(
        &self,
        object: &StoredObject,
        checksums: &Checksums,
    ) -> Result<(), StoreError> {
        for (algorithm, digest) in checksums.iter() {
            let path = self.checksum_path(algorithm, digest);
            let json = serde_json::to_vec(object).map_err(|source| StoreError::EncodeRecord {
                path: path.clone(),
                source,
            })?;
            write_atomically(&path, &json).await?;
        }

        Ok(())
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

    pub async fn digest(
        &self,
        key: &ObjectKey,
        algorithm: ChecksumAlgorithm,
    ) -> Result<String, StoreError> {
        let checksums = self.checksum(key, [algorithm]).await?;

        Ok(checksums
            .get(algorithm)
            .expect("ObjectStore::checksum computes every algorithm it is given")
            .to_owned())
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

    fn checksum_path(&self, algorithm: ChecksumAlgorithm, digest: &str) -> PathBuf {
        self.checksums
            .join(algorithm.name())
            .join(format!("{}.json", digest.to_ascii_lowercase()))
    }

    pub fn path(&self, key: &ObjectKey) -> PathBuf {
        let hash = key.to_hex();
        self.objects.join(&hash[0..2]).join(hash)
    }
}
