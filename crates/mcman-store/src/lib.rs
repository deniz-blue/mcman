use std::path::{Path, PathBuf};

use mcman_io::{
    file_lock::FileLock,
    fs::{
        create_directory, metadata_if_exists, remove_directory_tree_if_exists,
        remove_file_if_exists, FsError,
    },
};
use tempfile::TempDir;

mod error;
mod key;
mod object;
mod objects;
mod packages;
mod paths;
mod writer;

pub use error::StoreError;
pub use key::ObjectKey;
pub use object::StoredObject;
pub use objects::ObjectStore;
pub use packages::PackageStore;
pub use writer::ObjectWriter;

#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    objects: ObjectStore,
    packages: PackageStore,
    _held: FileLock,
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
            _held: FileLock::shared(&paths::lock(&path)).await?,
            objects: ObjectStore::new(&path),
            packages: PackageStore::new(&path),
            path,
        })
    }

    pub async fn clear(path: impl Into<PathBuf>) -> Result<(), StoreError> {
        let path = path.into();
        if metadata_if_exists(&path).await?.is_none() {
            return Ok(());
        }
        if metadata_if_exists(&paths::lock(&path)).await?.is_none() {
            return Err(StoreError::NotAStore { path });
        }

        let store = Self::open_exclusive(path).await?;

        for directory in paths::directories(&store.path) {
            remove_directory_tree_if_exists(&directory).await?;
        }

        create_store_layout(&store.path).await
    }

    async fn open_exclusive(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        create_store_layout(&path).await?;

        let store = Self {
            _held: FileLock::try_exclusive(&paths::lock(&path))?
                .ok_or_else(|| StoreError::InUse { path: path.clone() })?,
            objects: ObjectStore::new(&path),
            packages: PackageStore::new(&path),
            path,
        };
        store.clear_tmp().await?;

        Ok(store)
    }

    pub fn http_cache_path(&self) -> PathBuf {
        paths::http(&self.path)
    }

    pub fn seen_files_path(&self, manifest: &Path) -> PathBuf {
        let manifest = std::path::absolute(manifest).unwrap_or_else(|_| manifest.to_owned());

        self.record_named(manifest.as_os_str().as_encoded_bytes())
    }

    pub fn uploaded_files_path(&self, target: &str, destination: &str) -> PathBuf {
        self.record_named(format!("{target}\n{destination}").as_bytes())
    }

    fn record_named(&self, name: &[u8]) -> PathBuf {
        let name = blake3::hash(name).to_hex();

        paths::seen(&self.path).join(format!("{name}.json"))
    }

    pub fn objects(&self) -> &ObjectStore {
        &self.objects
    }

    pub fn packages(&self) -> &PackageStore {
        &self.packages
    }

    pub fn tmp(&self) -> Result<TempDir, StoreError> {
        let root = paths::tmp(&self.path);
        let directory = TempDir::new_in(&root)
            .map_err(FsError::wrap("could not create a directory in", root))?;

        Ok(directory)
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
            let is_directory = entry
                .file_type()
                .await
                .map_err(FsError::wrap("could not read", &path))?
                .is_dir();

            if is_directory {
                remove_directory_tree_if_exists(&path).await?;
            } else {
                remove_file_if_exists(&path).await?;
            }
        }

        Ok(())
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
        paths::checksums(store),
        paths::tmp(store),
        paths::packages(store),
    ] {
        create_directory(&directory).await?;
    }

    Ok(())
}
