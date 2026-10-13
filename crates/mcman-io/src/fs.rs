use std::{
    io,
    path::{Path, PathBuf},
};

use miette::Diagnostic;
use tempfile::NamedTempFile;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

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

        staged.persist(&to).map(drop).map_err(|error| error.error)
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
    create_parent(path).await?;
    let directory = parent_or_current(path);
    let staged = create_staged_file(directory)
        .map_err(FsError::wrap("could not create a file in", directory))?;
    let staged_path = staged.path().to_owned();
    let write_failed = |source| FsError::wrap("could not write to", &staged_path)(source);

    let mut file = tokio::fs::File::from_std(staged.as_file().try_clone().map_err(write_failed)?);
    file.write_all(contents).await.map_err(write_failed)?;
    file.sync_all().await.map_err(write_failed)?;

    if let Some(existing) = metadata_if_exists(path).await? {
        file.set_permissions(existing.permissions())
            .await
            .map_err(FsError::wrap("could not set permissions on", &staged_path))?;
    }

    staged
        .persist(path)
        .map_err(|error| FsError::wrap("could not move into", path)(error.error))?;

    Ok(())
}

fn parent_or_current(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

// tempfile creates files 0600 unless given a mode, and open(2) applies the umask to the mode given here.
#[cfg(unix)]
fn create_staged_file(directory: &Path) -> io::Result<NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;

    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o666))
        .tempfile_in(directory)
}

#[cfg(not(unix))]
fn create_staged_file(directory: &Path) -> io::Result<NamedTempFile> {
    NamedTempFile::new_in(directory)
}

pub async fn create_directory(path: &Path) -> Result<(), FsError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(FsError::wrap("could not create", path))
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
    let Some(parent) = path.parent() else {
        return Ok(());
    };

    tokio::fs::create_dir_all(parent)
        .await
        .map_err(FsError::wrap("could not create", parent))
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
    let mut permissions = tokio::fs::metadata(path)
        .await
        .map_err(FsError::wrap("could not read", path))?
        .permissions();
    permissions.set_readonly(true);

    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(FsError::wrap("could not set permissions on", path))
}

#[cfg(unix)]
pub async fn make_writable(path: &Path) -> Result<(), FsError> {
    use std::os::unix::fs::PermissionsExt;

    tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))
        .await
        .map_err(FsError::wrap("could not set permissions on", path))
}

#[cfg(not(unix))]
pub async fn make_writable(path: &Path) -> Result<(), FsError> {
    let mut permissions = tokio::fs::metadata(path)
        .await
        .map_err(FsError::wrap("could not read", path))?
        .permissions();
    permissions.set_readonly(false);

    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(FsError::wrap("could not set permissions on", path))
}

#[cfg(unix)]
pub async fn make_executable(path: &Path) -> Result<(), FsError> {
    use std::os::unix::fs::PermissionsExt;

    tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .await
        .map_err(FsError::wrap("could not set permissions on", path))
}

#[cfg(not(unix))]
pub async fn make_executable(_path: &Path) -> Result<(), FsError> {
    Ok(())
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

pub async fn files_under(folder: &Path) -> Result<Vec<PathBuf>, FsError> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_owned()];

    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(&directory)
            .await
            .map_err(FsError::wrap("read", &directory))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(FsError::wrap("read", &directory))?
        {
            let path = entry.path();
            let found = tokio::fs::metadata(&path)
                .await
                .map_err(FsError::wrap("read", &path))?;

            if found.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }

    files.sort();
    Ok(files)
}
