use std::path::{Component, Path, PathBuf};

use miette::Diagnostic;
use tempfile::NamedTempFile;
use thiserror::Error;
use tokio::io::AsyncReadExt;

#[derive(Debug, Error, Diagnostic)]
#[error("{action} `{}`", .path.display())]
pub struct FsError {
    action: &'static str,
    path: PathBuf,
    #[source]
    source: std::io::Error,
}

impl FsError {
    pub fn wrap(
        action: &'static str,
        path: impl Into<PathBuf>,
    ) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self {
            action,
            path,
            source,
        }
    }
}

const READ_CHUNK: usize = 64 * 1024;

pub struct ChunkReader {
    file: tokio::fs::File,
    path: PathBuf,
    chunk: Vec<u8>,
}

impl ChunkReader {
    pub async fn open(path: &Path) -> Result<Self, FsError> {
        let file = tokio::fs::File::open(path)
            .await
            .map_err(FsError::wrap("could not read", path))?;

        Ok(Self {
            file,
            path: path.to_owned(),
            chunk: vec![0; READ_CHUNK],
        })
    }

    pub async fn next_chunk(&mut self) -> Result<Option<&[u8]>, FsError> {
        let read = self
            .file
            .read(&mut self.chunk)
            .await
            .map_err(FsError::wrap("could not read", &self.path))?;

        Ok((read > 0).then(|| &self.chunk[..read]))
    }
}

pub fn normalize_path(path: impl AsRef<Path>) -> PathBuf {
    let normalized: PathBuf = path
        .as_ref()
        .components()
        .filter(|component| *component != Component::CurDir)
        .collect();

    if normalized.as_os_str().is_empty() {
        return PathBuf::from(".");
    }

    normalized
}

pub async fn reflink_or_copy(source: &Path, destination: &Path) -> Result<(), FsError> {
    create_parent(destination).await?;
    remove_file_if_exists(destination).await?;

    let (from, to) = (source.to_owned(), destination.to_owned());
    tokio::task::spawn_blocking(move || reflink_copy::reflink_or_copy(from, to))
        .await
        .expect("copying should not panic")
        .map_err(FsError::wrap("could not write", destination))?;

    make_writable(destination).await
}

pub async fn remove_file_if_exists(path: &Path) -> Result<(), FsError> {
    match tokio::fs::remove_file(path).await {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result.map_err(FsError::wrap("could not remove", path)),
    }
}

pub async fn remove_directory_if_empty(path: &Path) -> bool {
    tokio::fs::remove_dir(path).await.is_ok()
}

pub async fn move_file(source: &Path, destination: &Path) -> Result<(), FsError> {
    create_parent(destination).await?;

    if tokio::fs::rename(source, destination).await.is_ok() {
        return Ok(());
    }

    let directory = destination.parent().unwrap_or(Path::new("."));
    let staged = NamedTempFile::new_in(directory)
        .map_err(FsError::wrap("could not create a file in", directory))?;

    tokio::fs::copy(source, staged.path())
        .await
        .map_err(FsError::wrap("could not copy", source))?;

    staged
        .persist(destination)
        .map_err(|error| FsError::wrap("could not move into", destination)(error.error))?;

    tokio::fs::remove_file(source)
        .await
        .map_err(FsError::wrap("could not remove", source))
}

pub async fn write_atomically(path: &Path, contents: &[u8]) -> Result<(), FsError> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let staged = create_staged_file(directory)
        .map_err(FsError::wrap("could not create a file in", directory))?;

    tokio::fs::write(staged.path(), contents)
        .await
        .map_err(FsError::wrap("could not write to", staged.path()))?;

    if let Some(existing) = metadata_if_exists(path).await? {
        tokio::fs::set_permissions(staged.path(), existing.permissions())
            .await
            .map_err(FsError::wrap("could not set permissions on", staged.path()))?;
    }

    staged
        .persist(path)
        .map_err(|error| FsError::wrap("could not move into", path)(error.error))?;

    Ok(())
}

// tempfile creates files 0600 unless given a mode, and open(2) applies the umask to the mode given here.
#[cfg(unix)]
fn create_staged_file(directory: &Path) -> std::io::Result<NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;

    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o666))
        .tempfile_in(directory)
}

#[cfg(not(unix))]
fn create_staged_file(directory: &Path) -> std::io::Result<NamedTempFile> {
    NamedTempFile::new_in(directory)
}

pub async fn create_directory(path: &Path) -> Result<(), FsError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(FsError::wrap("could not create", path))
}

pub async fn metadata_if_exists(path: &Path) -> Result<Option<std::fs::Metadata>, FsError> {
    match tokio::fs::metadata(path).await {
        Ok(metadata) => Ok(Some(metadata)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(FsError::wrap("could not read", path)(source)),
    }
}

pub async fn canonicalize_if_exists(path: &Path) -> Result<Option<PathBuf>, FsError> {
    match tokio::fs::canonicalize(path).await {
        Ok(canonical) => Ok(Some(canonical)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(FsError::wrap("could not read", path)(source)),
    }
}

pub async fn create_parent(path: &Path) -> Result<(), FsError> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };

    tokio::fs::create_dir_all(parent)
        .await
        .map_err(FsError::wrap("could not create", parent))
}

pub async fn read_file(path: &Path) -> Result<Vec<u8>, FsError> {
    tokio::fs::read(path)
        .await
        .map_err(FsError::wrap("could not read", path))
}

pub async fn read_text(path: &Path) -> Result<String, FsError> {
    tokio::fs::read_to_string(path)
        .await
        .map_err(FsError::wrap("could not read", path))
}

pub async fn read_text_if_exists(path: &Path) -> Result<Option<String>, FsError> {
    match tokio::fs::read_to_string(path).await {
        Ok(text) => Ok(Some(text)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(FsError::wrap("could not read", path)(source)),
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
