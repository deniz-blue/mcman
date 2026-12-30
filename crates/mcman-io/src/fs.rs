use std::{
    io,
    path::{Path, PathBuf},
};

use miette::Diagnostic;
use tempfile::NamedTempFile;
use thiserror::Error;

use crate::staged_file::StagedFile;

#[derive(Debug, Error, Diagnostic)]
#[error("{action} `{}`", .path.display())]
pub struct FsError {
    action: &'static str,
    path: PathBuf,
    #[source]
    source: io::Error,
}

impl FsError {
    pub fn wrap(action: &'static str, path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self {
            action,
            path,
            source,
        }
    }
}

pub async fn reflink_or_copy(source: &Path, destination: &Path) -> Result<(), FsError> {
    copy_beside(source, destination, |staged, to| {
        staged.persist(to).map(drop).map_err(|error| error.error)
    })
    .await
}

/// Fails when something is already at `destination`.
pub async fn reflink_or_copy_new(source: &Path, destination: &Path) -> Result<(), FsError> {
    copy_beside(source, destination, |staged, to| {
        let persisted = staged.persist_noclobber(to);

        persisted.map(drop).map_err(|error| error.error)
    })
    .await
}

async fn copy_beside(
    source: &Path,
    destination: &Path,
    put: fn(NamedTempFile<Option<u64>>, &Path) -> io::Result<()>,
) -> Result<(), FsError> {
    create_parent(destination).await?;

    let (from, to) = (source.to_owned(), destination.to_owned());
    tokio::task::spawn_blocking(move || {
        let staged = tempfile::Builder::new().make_in(parent_or_current(&to), |staged| {
            // reflink-copy creates the file with create_new, so AlreadyExists means another file
            // holds this random name, and make_in retries with a new one.
            reflink_copy::reflink_or_copy(&from, staged).inspect_err(|error| {
                if error.kind() != io::ErrorKind::AlreadyExists {
                    std::fs::remove_file(staged).ok();
                }
            })
        })?;

        put(staged, &to)
    })
    .await
    .expect("copying should not panic")
    .map_err(FsError::wrap("could not write", destination))
}

pub async fn remove_file_if_exists(path: &Path) -> Result<(), FsError> {
    none_if_not_found(tokio::fs::remove_file(path).await)
        .map(drop)
        .map_err(FsError::wrap("could not remove", path))
}

pub async fn remove_directory_tree_if_exists(path: &Path) -> Result<(), FsError> {
    none_if_not_found(tokio::fs::remove_dir_all(path).await)
        .map(drop)
        .map_err(FsError::wrap("could not remove", path))
}

pub async fn remove_directory_if_empty(path: &Path) -> bool {
    tokio::fs::remove_dir(path).await.is_ok()
}

pub async fn move_file(source: &Path, destination: &Path) -> Result<(), FsError> {
    create_parent(destination).await?;

    match tokio::fs::rename(source, destination).await {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            reflink_or_copy(source, destination).await?;
            tokio::fs::remove_file(source)
                .await
                .map_err(FsError::wrap("could not remove", source))
        }
        result => result.map_err(FsError::wrap("could not move", source)),
    }
}

pub async fn write_atomically(path: &Path, contents: &[u8]) -> Result<(), FsError> {
    let mut staged = StagedFile::create_beside(path).await?;
    staged.write_all(contents).await?;
    staged.persist(path).await
}

pub(crate) fn parent_or_current(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

pub async fn create_directory(path: &Path) -> Result<(), FsError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(FsError::wrap("could not create", path))
}

pub async fn metadata(path: &Path) -> Result<std::fs::Metadata, FsError> {
    tokio::fs::metadata(path)
        .await
        .map_err(FsError::wrap("could not read", path))
}

pub async fn metadata_if_exists(path: &Path) -> Result<Option<std::fs::Metadata>, FsError> {
    none_if_not_found(tokio::fs::metadata(path).await)
        .map_err(FsError::wrap("could not read", path))
}

pub async fn canonicalize_if_exists(path: &Path) -> Result<Option<PathBuf>, FsError> {
    none_if_not_found(tokio::fs::canonicalize(path).await)
        .map_err(FsError::wrap("could not read", path))
}

pub async fn create_parent(path: &Path) -> Result<(), FsError> {
    create_directory(parent_or_current(path)).await
}

pub async fn read_text(path: &Path) -> Result<String, FsError> {
    tokio::fs::read_to_string(path)
        .await
        .map_err(FsError::wrap("could not read", path))
}

pub async fn read_text_if_exists(path: &Path) -> Result<Option<String>, FsError> {
    none_if_not_found(tokio::fs::read_to_string(path).await)
        .map_err(FsError::wrap("could not read", path))
}

fn none_if_not_found<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn make_read_only(path: &Path) -> Result<(), FsError> {
    set_read_only(path, true).await
}

#[cfg(unix)]
pub async fn make_writable(path: &Path) -> Result<(), FsError> {
    set_mode(path, 0o644).await
}

#[cfg(not(unix))]
pub async fn make_writable(path: &Path) -> Result<(), FsError> {
    set_read_only(path, false).await
}

#[cfg(unix)]
pub async fn make_executable(path: &Path) -> Result<(), FsError> {
    set_mode(path, 0o755).await
}

#[cfg(not(unix))]
pub async fn make_executable(_path: &Path) -> Result<(), FsError> {
    Ok(())
}

async fn set_read_only(path: &Path, read_only: bool) -> Result<(), FsError> {
    let mut permissions = metadata(path).await?.permissions();
    permissions.set_readonly(read_only);
    set_permissions(path, permissions).await
}

#[cfg(unix)]
async fn set_mode(path: &Path, mode: u32) -> Result<(), FsError> {
    use std::os::unix::fs::PermissionsExt;

    set_permissions(path, std::fs::Permissions::from_mode(mode)).await
}

async fn set_permissions(path: &Path, permissions: std::fs::Permissions) -> Result<(), FsError> {
    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(FsError::wrap("could not set permissions on", path))
}

#[cfg(unix)]
pub fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;

    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
pub fn is_executable(_metadata: &std::fs::Metadata) -> bool {
    false
}

pub const GIT_DIRECTORY: &str = ".git";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderEntry {
    pub path: PathBuf,
    pub is_directory: bool,
}

pub async fn entries_in(
    directory: &Path,
    skipped_names: &[&str],
) -> Result<Vec<FolderEntry>, FsError> {
    let mut entries = tokio::fs::read_dir(directory)
        .await
        .map_err(FsError::wrap("could not read", directory))?;
    let mut listed = Vec::new();

    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(FsError::wrap("could not read", directory))?
    {
        if skipped_names.iter().any(|name| entry.file_name() == *name) {
            continue;
        }

        let path = entry.path();
        let is_directory = metadata(&path).await?.is_dir();
        listed.push(FolderEntry { path, is_directory });
    }

    Ok(listed)
}

pub async fn files_under(folder: &Path, skipped_names: &[&str]) -> Result<Vec<PathBuf>, FsError> {
    let mut files = Vec::new();
    let mut pending = vec![(folder.to_owned(), Vec::new())];

    while let Some((directory, mut above)) = pending.pop() {
        let real = tokio::fs::canonicalize(&directory)
            .await
            .map_err(FsError::wrap("could not read", &directory))?;
        if above.contains(&real) {
            let loops = std::io::Error::other("it links back to a folder that holds it");
            return Err(FsError::wrap("could not read", &directory)(loops));
        }
        above.push(real);

        for listed in entries_in(&directory, skipped_names).await? {
            if listed.is_directory {
                pending.push((listed.path, above.clone()));
            } else {
                files.push(listed.path);
            }
        }
    }

    files.sort();
    Ok(files)
}
