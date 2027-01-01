use std::path::{Path, PathBuf};

use mcman_io::fs::{read_text, FsError};
use mcman_model::{
    lockfile::{lockfile_path, Lockfile, LockfileError},
    target::ResolvedTarget,
};
use miette::{Diagnostic, Report};
use thiserror::Error;

use mcman_resolve::{
    git::{run_git, GitError},
    locking::LockedLines,
    project::Project,
    update::load_lockfile,
};

#[derive(Debug, Error, Diagnostic)]
pub enum LockfileVersionError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Git(#[from] GitError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Read(#[from] FsError),

    #[error("the manifest or the lockfile cannot be read")]
    Unreadable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

pub enum LockfileVersion {
    File(PathBuf),
    Revision { name: String, manifest: PathBuf },
}

impl LockfileVersion {
    pub async fn read(&self) -> Result<Vec<ResolvedTarget>, LockfileVersionError> {
        match self {
            Self::File(manifest) => read_from_disk(manifest).await,
            Self::Revision { name, manifest } => read_from_git(name, manifest).await,
        }
    }
}

async fn read_from_disk(manifest: &Path) -> Result<Vec<ResolvedTarget>, LockfileVersionError> {
    let text = read_text(manifest).await?;
    let lockfile = load_lockfile(manifest).await.map_err(unreadable)?;
    let lockfile = lockfile.ok_or_else(|| unreadable(Report::msg("there is no lockfile")))?;

    locked_targets(manifest, text, &lockfile)
}

async fn read_from_git(
    revision: &str,
    manifest: &Path,
) -> Result<Vec<ResolvedTarget>, LockfileVersionError> {
    let folder = manifest
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let at = folder.to_string_lossy();
    let git = async |command: &'static str, arguments: &[&str]| {
        let mut all = vec!["-C", &*at, command];
        all.extend(arguments);

        run_git(command, &at, &all).await
    };
    let wanted = format!("{revision}^{{commit}}");
    let found = git("rev-parse", &["--verify", "--end-of-options", &wanted]).await?;
    let commit = found.trim();
    let committed = async |file: &Path| -> Result<Option<String>, GitError> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if git("ls-tree", &[commit, "--", &name]).await?.is_empty() {
            return Ok(None);
        }
        let blob = format!("{commit}:./{name}");

        git("cat-file", &["blob", &blob]).await.map(Some)
    };

    let Some(text) = committed(manifest).await? else {
        return Ok(Vec::new());
    };
    let lockfile = match committed(&lockfile_path(manifest)).await? {
        Some(written) => {
            let name = format!("{revision}:mcman.lock");
            let parsed = Lockfile::parse(&name, &written).map_err(unreadable_lockfile)?;

            parsed.ok_or_else(|| unreadable(Report::msg("the lockfile is version 1")))?
        }
        None => Lockfile::default(),
    };

    locked_targets(manifest, text, &lockfile)
}

fn locked_targets(
    manifest: &Path,
    text: String,
    lockfile: &Lockfile,
) -> Result<Vec<ResolvedTarget>, LockfileVersionError> {
    let project = Project::from_text(manifest.to_owned(), text).map_err(unreadable)?;
    let locked = LockedLines::of(lockfile);
    let targets = project.flat.targets.iter();

    Ok(targets.map(|target| locked.target(target)).collect())
}

fn unreadable(report: Report) -> LockfileVersionError {
    LockfileVersionError::Unreadable(report.into())
}

fn unreadable_lockfile(error: LockfileError) -> LockfileVersionError {
    LockfileVersionError::Unreadable(Box::new(error))
}
