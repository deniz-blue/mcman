use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
};

use mcman_io::{
    file_stamp::FileStamp,
    fs::{metadata, metadata_if_exists, read_text_if_exists, write_atomically, FsError},
};
use mcman_store::ObjectKey;
use miette::{IntoDiagnostic, Result};
use serde::{Deserialize, Serialize};

use crate::install::path_content::PathContent;

const RECORD_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenFile {
    #[serde(flatten)]
    pub stamp: FileStamp,
    pub key: ObjectKey,
}

#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    files: BTreeMap<PathBuf, SeenFile>,
}

#[derive(Default)]
pub struct SeenFiles {
    files: Mutex<BTreeMap<PathBuf, SeenFile>>,
    changed: AtomicBool,
}

impl SeenFiles {
    pub async fn load(record: &Path) -> Self {
        Self {
            files: Mutex::new(Self::read(record).await.unwrap_or_default()),
            ..Self::default()
        }
    }

    async fn read(record: &Path) -> Option<BTreeMap<PathBuf, SeenFile>> {
        let saved = metadata_if_exists(record).await.ok()??.modified().ok()?;
        let text = read_text_if_exists(record).await.ok()??;
        let mut held: Record = serde_json::from_str(&text).ok()?;
        held.files
            .retain(|_, seen| seen.stamp.shows_any_change_since(saved));

        (held.version == RECORD_VERSION).then_some(held.files)
    }

    pub async fn save(&self, record: &Path) {
        if !self.changed.load(Ordering::Relaxed) {
            return;
        }

        let held = self.locked().clone();
        let mut files = BTreeMap::new();
        for (path, seen) in held {
            if metadata_if_exists(&path).await.ok().flatten().is_some() {
                files.insert(path, seen);
            }
        }

        let held = Record {
            version: RECORD_VERSION,
            files,
        };
        if let Ok(json) = serde_json::to_vec(&held) {
            let _ = write_atomically(record, &json).await;
        }
    }

    pub(crate) async fn content(&self, path: &Path) -> Result<PathContent> {
        let path = std::path::absolute(path).into_diagnostic()?;
        let last = self.locked().get(&path).cloned();
        let (content, now) = PathContent::read_since(&path, last.as_ref()).await?;
        if now != last {
            self.replace(path, now);
        }

        Ok(content)
    }

    pub(crate) async fn remember(&self, path: &Path, key: ObjectKey) -> Result<()> {
        let path = std::path::absolute(path).into_diagnostic()?;
        let found = metadata(&path).await?;
        let stamp = FileStamp::of(&found).map_err(FsError::wrap("could not read", &path))?;
        self.replace(path, Some(SeenFile { stamp, key }));

        Ok(())
    }

    fn replace(&self, path: PathBuf, seen: Option<SeenFile>) {
        let mut files = self.locked();
        match seen {
            Some(seen) => files.insert(path, seen),
            None => files.remove(&path),
        };
        self.changed.store(true, Ordering::Relaxed);
    }

    fn locked(&self) -> MutexGuard<'_, BTreeMap<PathBuf, SeenFile>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
