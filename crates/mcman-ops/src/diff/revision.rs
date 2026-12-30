use std::path::{Path, PathBuf};

use mcman_io::kdl_file::{read_kdl_file_or_default, KdlFileError};
use mcman_kdl::{KdlParseError, KdlRead};
use mcman_model::lockfile::{lockfile_path, Lockfile};
use miette::Diagnostic;
use thiserror::Error;

use mcman_resolve::git::{run_git, GitError};

#[derive(Debug, Error, Diagnostic)]
pub enum LockfileVersionError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Git(#[from] GitError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Read(#[from] KdlFileError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Parse(#[from] KdlParseError),
}

pub enum LockfileVersion {
    File(PathBuf),
    Revision { name: String, manifest: PathBuf },
}

impl LockfileVersion {
    pub async fn read(&self) -> Result<Lockfile, LockfileVersionError> {
        match self {
            Self::File(path) => Ok(read_kdl_file_or_default(path).await?),
            Self::Revision { name, manifest } => read_from_git(name, manifest).await,
        }
    }
}

async fn read_from_git(revision: &str, manifest: &Path) -> Result<Lockfile, LockfileVersionError> {
    let lockfile = lockfile_path(manifest);
    let folder = lockfile
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let at = folder.to_string_lossy();
    let name = lockfile
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let git = async |command: &'static str, arguments: &[&str]| {
        let mut all = vec!["-C", &*at, command];
        all.extend(arguments);

        run_git(command, &at, &all).await
    };

    let wanted = format!("{revision}^{{commit}}");
    let found = git("rev-parse", &["--verify", "--end-of-options", &wanted]).await?;
    let commit = found.trim();

    if git("ls-tree", &[commit, "--", &name]).await?.is_empty() {
        return Ok(Lockfile::default());
    }

    let blob = format!("{commit}:./{name}");
    let text = git("cat-file", &["blob", &blob]).await?;

    Ok(Lockfile::parse_from_str(
        &format!("{revision}:{name}"),
        &text,
    )?)
}
