use std::path::{Path, PathBuf};

pub(super) fn objects(store: &Path) -> PathBuf {
    store.join("objects")
}

pub(super) fn tmp(store: &Path) -> PathBuf {
    store.join("tmp")
}

pub(super) fn logs(store: &Path) -> PathBuf {
    store.join("logs")
}

pub(super) fn packages(store: &Path) -> PathBuf {
    store.join("packages")
}

pub(super) fn checksums(store: &Path) -> PathBuf {
    store.join("checksums")
}

pub(super) fn http(store: &Path) -> PathBuf {
    store.join("http")
}

pub(super) fn seen(store: &Path) -> PathBuf {
    store.join("seen")
}

pub(super) fn directories(store: &Path) -> [PathBuf; 7] {
    [
        objects(store),
        checksums(store),
        packages(store),
        logs(store),
        http(store),
        seen(store),
        tmp(store),
    ]
}

pub(super) fn lock(store: &Path) -> PathBuf {
    store.join("lock")
}
