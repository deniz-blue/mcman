use std::{
    fs::{File, TryLockError},
    path::Path,
};

use crate::fs::FsError;

#[derive(Debug)]
pub struct FileLock {
    _file: File,
}

impl FileLock {
    pub async fn shared(path: &Path) -> Result<Self, FsError> {
        let path = path.to_owned();
        tokio::task::spawn_blocking(move || {
            let file = create(&path)?;
            file.lock_shared()
                .map_err(FsError::wrap("could not lock", &path))?;
            Ok(Self { _file: file })
        })
        .await
        .expect("locking should not panic")
    }

    pub fn try_exclusive(path: &Path) -> Result<Option<Self>, FsError> {
        let file = create(path)?;

        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(source)) => Err(FsError::wrap("could not lock", path)(source)),
        }
    }
}

fn create(path: &Path) -> Result<File, FsError> {
    File::create(path).map_err(FsError::wrap("could not create", path))
}
