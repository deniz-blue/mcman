use std::path::{Path, PathBuf};

use mcman_io::fs::{read_text_if_exists, write_atomically};
use serde::{de::DeserializeOwned, Serialize};

use crate::{paths, StoreError};

#[derive(Debug)]
pub struct PackageStore {
    records: PathBuf,
    logs: PathBuf,
}

impl PackageStore {
    pub(crate) fn new(store: &Path) -> Self {
        Self {
            records: paths::packages(store),
            logs: paths::logs(store),
        }
    }

    pub async fn read_record<T: DeserializeOwned>(
        &self,
        package: &blake3::Hash,
    ) -> Result<Option<T>, StoreError> {
        let Some(text) = read_text_if_exists(&self.record_path(package)).await? else {
            return Ok(None);
        };

        Ok(serde_json::from_str(&text).ok())
    }

    pub async fn write_record<T: Serialize + ?Sized>(
        &self,
        package: &blake3::Hash,
        record: &T,
    ) -> Result<(), StoreError> {
        let path = self.record_path(package);
        let json = serde_json::to_vec(record).map_err(|source| StoreError::EncodeRecord {
            path: path.clone(),
            source,
        })?;

        Ok(write_atomically(&path, &json).await?)
    }

    pub async fn read_record_of_file<T: DeserializeOwned>(
        &self,
        sha512: &str,
    ) -> Result<Option<T>, StoreError> {
        self.read_record(&of_file(sha512)).await
    }

    pub async fn write_record_of_file<T: Serialize + ?Sized>(
        &self,
        sha512: &str,
        record: &T,
    ) -> Result<(), StoreError> {
        self.write_record(&of_file(sha512), record).await
    }

    pub fn log_path(&self, package: &blake3::Hash) -> PathBuf {
        self.logs.join(format!("{}.log", package.to_hex()))
    }

    fn record_path(&self, package: &blake3::Hash) -> PathBuf {
        self.records.join(format!("{}.json", package.to_hex()))
    }
}

fn of_file(sha512: &str) -> blake3::Hash {
    blake3::hash(format!("file {sha512}").as_bytes())
}
