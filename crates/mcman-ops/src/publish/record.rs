use std::{collections::BTreeMap, path::Path};

use mcman_io::{
    fs::{read_text_if_exists, write_atomically},
    relative_path::RelativePath,
};
use mcman_store::ObjectKey;
use serde::{Deserialize, Serialize};

use crate::publish::remote::RemoteEntry;

const RECORD_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub(crate) struct UploadRecord {
    version: u32,
    files: BTreeMap<RelativePath, UploadedFile>,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct UploadedFile {
    length: u64,
    modified: i64,
    key: ObjectKey,
}

impl Default for UploadRecord {
    fn default() -> Self {
        Self {
            version: RECORD_VERSION,
            files: BTreeMap::new(),
        }
    }
}

impl UploadRecord {
    pub async fn load(record: &Path) -> Self {
        let text = read_text_if_exists(record).await.ok().flatten();

        text.and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|held| held.version == RECORD_VERSION)
            .unwrap_or_default()
    }

    pub async fn save(&self, record: &Path) {
        if let Ok(json) = serde_json::to_vec(self) {
            let _ = write_atomically(record, &json).await;
        }
    }

    pub fn looks_unchanged(
        &self,
        path: &RelativePath,
        entry: RemoteEntry,
        key: &ObjectKey,
    ) -> bool {
        self.files.get(path) == Some(&UploadedFile::new(entry, key))
    }

    pub fn remember(&mut self, path: &RelativePath, entry: RemoteEntry, key: &ObjectKey) {
        self.files
            .insert(path.clone(), UploadedFile::new(entry, key));
    }

    pub fn forget(&mut self, path: &RelativePath) {
        self.files.remove(path);
    }
}

impl UploadedFile {
    fn new(entry: RemoteEntry, key: &ObjectKey) -> Self {
        Self {
            length: entry.length,
            modified: entry.modified,
            key: key.clone(),
        }
    }
}
