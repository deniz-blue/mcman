use std::{
    collections::HashSet,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use miette::Diagnostic;
use tempfile::NamedTempFile;
use thiserror::Error;
use walkdir::{DirEntry, WalkDir};

use crate::{relative_path::RelativePath, staged_file::StagedFile};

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

pub fn read(path: &Path) -> Result<Vec<u8>, FsError> {
    std::fs::read(path).map_err(FsError::wrap("could not read", path))
}

pub fn paths_in(folder: &Path) -> Result<Vec<PathBuf>, FsError> {
    std::fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
        .map_err(FsError::wrap("could not read", folder))
}

pub fn paths_in_if_exists(folder: &Path) -> Result<Vec<PathBuf>, FsError> {
    match paths_in(folder) {
        Err(error) if error.source.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        listed => listed,
    }
}

pub fn files_under(folder: &Path, skipped_names: &[&str]) -> Result<Vec<PathBuf>, FsError> {
    files_found_by(WalkDir::new(folder).follow_links(true), |entry| {
        !skipped_names.iter().any(|name| entry.file_name() == *name)
    })
}

pub fn count_files_under(folder: &Path, skipped_names: &[&str]) -> Result<usize, FsError> {
    let mut files = walked_files(WalkDir::new(folder).follow_links(true), |entry| {
        !skipped_names.iter().any(|name| entry.file_name() == *name)
    });

    files.try_fold(0, |count, file| file.map(|_| count + 1))
}

pub fn files_found_by(
    walk: WalkDir,
    enters: impl Fn(&DirEntry) -> bool,
) -> Result<Vec<PathBuf>, FsError> {
    let mut files: Vec<PathBuf> = walked_files(walk, enters).collect::<Result<_, _>>()?;

    files.sort();
    Ok(files)
}

fn walked_files(
    walk: WalkDir,
    enters: impl Fn(&DirEntry) -> bool,
) -> impl Iterator<Item = Result<PathBuf, FsError>> {
    walk.into_iter()
        .filter_entry(move |entry| entry.depth() == 0 || enters(entry))
        .filter_map(|entry| match entry {
            Ok(entry) => entry.path().is_file().then(|| Ok(entry.into_path())),
            Err(error) => {
                let path = error.path().map(Path::to_owned).unwrap_or_default();

                Some(Err(FsError::wrap("could not read", path)(error.into())))
            }
        })
}

pub fn path_inside(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let found = folder.join(RelativePath::parse(name).map_err(io::Error::other)?);
    let Ok(target) = std::fs::canonicalize(&found) else {
        return Ok(found);
    };
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    if target.starts_with(std::fs::canonicalize(folder)?) {
        return Ok(found);
    }

    Err(io::Error::other(format!(
        "it links to `{}`, outside the pack's folder",
        target.display()
    )))
}

#[derive(Debug)]
pub struct OutwardLink {
    pub link: PathBuf,
    pub target: PathBuf,
}

pub fn first_link_leaving(
    folder: &Path,
    taken: &Path,
    skipped_names: &[&str],
) -> Result<Option<OutwardLink>, FsError> {
    let canonical =
        |path: &Path| std::fs::canonicalize(path).map_err(FsError::wrap("could not read", path));
    let root = canonical(folder)?;
    let skips = |name: &OsStr| skipped_names.iter().any(|skipped| name == *skipped);
    let stays = |reached: &Path| {
        reached
            .strip_prefix(&root)
            .is_ok_and(|inside| !inside.iter().next().is_some_and(skips))
    };

    let start = canonical(&root.join(taken))?;
    if !stays(&start) {
        return Ok(Some(OutwardLink {
            link: taken.to_owned(),
            target: start,
        }));
    }
    let mut to_walk = vec![start];
    let mut walked = HashSet::new();

    while let Some(from) = to_walk.pop() {
        if !walked.insert(from.clone()) {
            continue;
        }
        let walk = WalkDir::new(&from).sort_by_file_name().into_iter();

        for entry in walk.filter_entry(|entry| entry.depth() == 0 || !skips(entry.file_name())) {
            let entry = entry.map_err(|error| {
                let path = error.path().map(Path::to_owned).unwrap_or_default();

                FsError::wrap("could not read", path)(error.into())
            })?;
            if !entry.path_is_symlink() {
                continue;
            }
            let target = std::fs::read_link(entry.path())
                .map_err(FsError::wrap("could not read", entry.path()))?;
            let pointed_at = entry.path().parent().unwrap_or(&root).join(&target);
            let reached = std::fs::canonicalize(&pointed_at)
                .unwrap_or_else(|_| path_clean::clean(&pointed_at));

            if !stays(&reached) {
                let link = entry.path().strip_prefix(&root).unwrap_or(entry.path());

                return Ok(Some(OutwardLink {
                    link: link.to_owned(),
                    target,
                }));
            }
            if reached.is_dir() {
                to_walk.push(reached);
            }
        }
    }

    Ok(None)
}

pub fn slashed_name(folder: &Path, file: &Path) -> String {
    let below = file.strip_prefix(folder).unwrap_or(file);

    below
        .iter()
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
