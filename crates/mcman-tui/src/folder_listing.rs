use std::path::{Path, PathBuf};

use mcman_edit::OnDisk;
use mcman_io::fs::{paths_in, GIT_DIRECTORY};
use miette::Result;

pub(crate) fn list_folder(folder: &Path) -> Result<Vec<OnDisk>> {
    let mut found: Vec<OnDisk> = paths_in(folder)?
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name != GIT_DIRECTORY))
        .map(on_disk_at)
        .collect();
    found.sort_by_cached_key(|found| {
        let is_a_file = matches!(found, OnDisk::File { .. });

        (is_a_file, found.name().to_lowercase())
    });

    Ok(found)
}

pub(crate) fn file_size(path: &Path) -> std::result::Result<u64, String> {
    std::fs::metadata(path)
        .map(|found| found.len())
        .map_err(|error| error.to_string())
}

fn on_disk_at(path: PathBuf) -> OnDisk {
    if path.is_dir() {
        return OnDisk::Folder(path);
    }
    let size = Some(file_size(&path));

    OnDisk::File { path, size }
}
