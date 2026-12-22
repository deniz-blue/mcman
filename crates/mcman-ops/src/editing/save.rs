use std::path::{Path, PathBuf};

use mcman_edit::{FileChange, PackDocument};
use mcman_io::{
    fs::{create_parent, read_text_if_exists, remove_file_if_exists, write_atomically},
    kdl_file::read_kdl_file_or_default,
};
use mcman_kdl::{KdlRead, KdlWrite};
use mcman_model::{
    flat,
    lockfile::{lockfile_path, Lockfile},
    manifest::Manifest,
};
use mcman_output::TaskHandle;
use miette::{Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;

use crate::{
    context::AppContext,
    editing::PackFile,
    resolve::{resolve_all, LockfileReuse},
};

#[derive(Debug, Error, Diagnostic)]
pub enum SaveError {
    #[error("`{}` changed on disk since it was opened", .0.display())]
    ChangedOnDisk(PathBuf),
}

pub struct SavePlan {
    pub changes: Vec<FileChange>,
    pub lock_problem: Option<String>,
}

pub async fn plan_save(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
) -> Result<SavePlan> {
    let mut changes = document.changes();
    let mut lock_problem = None;

    if let PackFile::Manifest(path) = file {
        let again = document.entries_to_resolve_again();
        if !changes.is_empty() || !again.is_empty() {
            match lock_change(ctx, path, &changes, again).await {
                Ok(change) => changes.extend(change),
                Err(report) => lock_problem = Some(describe(&report)),
            }
        }
    }

    Ok(SavePlan {
        changes,
        lock_problem,
    })
}

fn describe(report: &miette::Report) -> String {
    report
        .chain()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

async fn lock_change(
    ctx: &AppContext,
    manifest_path: &Path,
    changes: &[FileChange],
    again: Vec<String>,
) -> Result<Option<FileChange>> {
    let text = match changes.first().and_then(|change| change.after.clone()) {
        Some(text) => text,
        None => mcman_io::fs::read_text(manifest_path).await?,
    };
    let manifest = Manifest::parse_from_str(&manifest_path.to_string_lossy(), &text)?;
    let flat = flat::from_manifest(&manifest).into_diagnostic()?;
    let path = lockfile_path(manifest_path);
    let before = read_text_if_exists(&path).await?;
    let held: Lockfile = read_kdl_file_or_default(&path).await?;
    let reuse = match again.is_empty() {
        true => LockfileReuse::Prefer,
        false => LockfileReuse::Except(again),
    };
    let targets = resolve_all(
        ctx,
        manifest_path,
        &flat,
        &held,
        &reuse,
        &TaskHandle::silent(),
    )
    .await?;

    if targets == held.targets {
        return Ok(None);
    }
    let after = held.with_targets(targets).to_kdl_str();

    Ok(Some(FileChange {
        path,
        before,
        after: Some(after),
    }))
}

/// Writes every file, or nothing when one of them is no longer what it was read as.
pub async fn write_changes(changes: &[FileChange]) -> Result<()> {
    for change in changes {
        if read_text_if_exists(&change.path).await? != change.before {
            return Err(SaveError::ChangedOnDisk(change.path.clone()).into());
        }
    }

    for change in changes {
        match &change.after {
            Some(text) => {
                create_parent(&change.path).await?;
                write_atomically(&change.path, text.as_bytes()).await?;
            }
            None => remove_file_if_exists(&change.path).await?,
        }
    }

    Ok(())
}
