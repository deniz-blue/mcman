use std::path::{Path, PathBuf};

use mcman_edit::{FileChange, PackDocument};
use mcman_io::{
    fs::{canonicalize_if_exists, read_text_if_exists, remove_file_if_exists},
    kdl_file::read_kdl_file_or_default,
    staged_file::StagedFile,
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
    broken::UnlockedEntry,
    context::AppContext,
    editing::{open::open_document, PackFile},
    resolve::{has_entry_named, resolve_all, LockfileReuse},
    with_causes,
};

#[derive(Debug, Error, Diagnostic)]
pub enum SaveError {
    #[error("`{}` changed on disk since it was opened", .0.display())]
    ChangedOnDisk(PathBuf),
}

pub struct SavePlan {
    pub changes: Vec<FileChange>,
    pub lock_problem: Option<LockProblem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockProblem {
    LockfileNotUpdated(String),
    EntriesNotLocked(Vec<UnlockedEntry>),
}

pub async fn plan_save(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
) -> Result<SavePlan> {
    let mut on_disk = open_document(file)?;
    on_disk.replay(&document.changes()).into_diagnostic()?;
    let mut changes = on_disk.changes();
    let mut lock_problem = None;

    if let PackFile::Manifest(path) = file {
        let again = document.entries_to_resolve_again();
        if !changes.is_empty() || !again.is_empty() {
            match lock_change(ctx, path, &changes, again).await {
                Ok(locked) => {
                    changes.extend(locked.change);
                    lock_problem = locked.problem;
                }
                Err(report) => {
                    let causes = with_causes(&report);
                    lock_problem = Some(LockProblem::LockfileNotUpdated(causes));
                }
            }
        }
    }

    Ok(SavePlan {
        changes,
        lock_problem,
    })
}

struct LockChange {
    change: Option<FileChange>,
    problem: Option<LockProblem>,
}

async fn lock_change(
    ctx: &AppContext,
    manifest_path: &Path,
    changes: &[FileChange],
    again: Vec<String>,
) -> Result<LockChange> {
    let text = match changes.first().and_then(|change| change.after.clone()) {
        Some(text) => text,
        None => mcman_io::fs::read_text(manifest_path).await?,
    };
    let manifest = Manifest::parse_from_str(&manifest_path.to_string_lossy(), &text)?;
    let flat = flat::from_manifest(&manifest).into_diagnostic()?;
    let again: Vec<String> = again
        .into_iter()
        .filter(|name| {
            flat.targets
                .iter()
                .any(|target| has_entry_named(target, name))
        })
        .collect();
    let path = lockfile_path(manifest_path);
    let before = read_text_if_exists(&path).await?;
    let held: Lockfile = read_kdl_file_or_default(&path).await?;
    let reuse = match again.is_empty() {
        true => LockfileReuse::Prefer,
        false => LockfileReuse::Except(again),
    };
    let resolution = resolve_all(
        ctx,
        manifest_path,
        &flat,
        &held,
        &reuse,
        &TaskHandle::silent(),
    )
    .await?;
    let broken = resolution.broken;
    let problem = (!broken.is_empty()).then(|| LockProblem::EntriesNotLocked(broken.unlocked()));
    let lockfile = Lockfile::default().with_targets(resolution.targets);
    let change = (!lockfile.has_the_same_targets_as(&held)).then(|| FileChange {
        path,
        before,
        after: Some(lockfile.to_kdl_str()),
    });

    Ok(LockChange { change, problem })
}

pub async fn write_changes(changes: &[FileChange]) -> Result<()> {
    for change in changes {
        if read_text_if_exists(&change.path).await? != change.before {
            return Err(SaveError::ChangedOnDisk(change.path.clone()).into());
        }
    }

    let mut staged = Vec::new();
    for change in changes {
        let Some(text) = &change.after else {
            continue;
        };
        let destination = canonicalize_if_exists(&change.path)
            .await?
            .unwrap_or_else(|| change.path.clone());
        let mut file = StagedFile::create_beside(&destination).await?;
        file.write_all(text.as_bytes()).await?;
        staged.push((file, destination));
    }

    for (file, destination) in staged {
        file.persist(&destination).await?;
    }
    for change in changes.iter().filter(|change| change.after.is_none()) {
        remove_file_if_exists(&change.path).await?;
    }

    Ok(())
}
