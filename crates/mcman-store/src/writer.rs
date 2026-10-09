use mcman_io::fs::FsError;
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

use crate::{ObjectKey, ObjectStore, StoreError, StoredObject};

impl ObjectStore {
    pub async fn write(&self) -> Result<ObjectWriter<'_>, StoreError> {
        let handle = self.tmp_file()?;
        let file = handle
            .reopen()
            .map_err(FsError::wrap("could not open", handle.path()))?;

        Ok(ObjectWriter {
            objects: self,
            file: tokio::fs::File::from_std(file),
            handle,
            hasher: blake3::Hasher::new(),
            size: 0,
        })
    }
}

#[derive(Debug)]
pub struct ObjectWriter<'a> {
    objects: &'a ObjectStore,
    handle: NamedTempFile,
    file: tokio::fs::File,
    hasher: blake3::Hasher,
    size: u64,
}

impl ObjectWriter<'_> {
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        self.hasher.update(bytes);
        self.size += bytes.len() as u64;
        self.file
            .write_all(bytes)
            .await
            .map_err(FsError::wrap("could not write to", self.handle.path()))?;

        Ok(())
    }

    pub async fn finish(mut self) -> Result<StoredObject, StoreError> {
        self.file
            .flush()
            .await
            .map_err(FsError::wrap("could not write to", self.handle.path()))?;
        self.file
            .sync_all()
            .await
            .map_err(FsError::wrap("could not write to", self.handle.path()))?;
        drop(self.file);

        let key = ObjectKey(self.hasher.finalize());
        let staged = self.handle.into_temp_path();
        self.objects.adopt(&staged, &key).await?;

        Ok(StoredObject {
            key,
            size: self.size,
        })
    }
}
