use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use mcman_edit::{instance::DISABLED_SUFFIX, FileChange, FileContents, PackDocument};
use mcman_io::{
    fs::{canonicalize_if_exists, read_text_if_exists, remove_file_if_exists},
    kdl_file::read_kdl_file_or_default,
    location::Location,
    staged_file::StagedFile,
};
use mcman_kdl::{KdlRead, KdlWrite};
use mcman_model::{
    flat,
    lockfile::{lockfile_path, Lockfile},
    manifest::Manifest,
};
use mcman_output::TaskHandle;
use miette::{bail, miette, Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;
use url::Url;
use zip::{write::FileOptions, DateTime, ZipArchive, ZipWriter};

use crate::{
    broken::UnlockedEntry,
    context::AppContext,
    editing::{
        instance::check_game_is_closed,
        modpack_files::{digest_in_archive, digest_of_file},
        open::open_document,
        PackFile,
    },
    package_cache::download::{find_or_copy_into_store, is_a_zip},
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
    fetch_downloads(ctx, &mut changes).await?;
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
    let first = changes.first().and_then(|change| change.after.as_ref());
    let text = match first.and_then(FileContents::text) {
        Some(text) => text.to_owned(),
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
        before: before.map(FileContents::Text),
        after: Some(FileContents::Text(lockfile.to_kdl_str())),
    });

    Ok(LockChange { change, problem })
}

async fn fetch_downloads(ctx: &AppContext, changes: &mut [FileChange]) -> Result<()> {
    for change in changes {
        let Some(FileContents::Download {
            url,
            checksums,
            stored,
        }) = &mut change.after
        else {
            continue;
        };
        let location = Location::Url(Url::parse(url).into_diagnostic()?);
        let object = find_or_copy_into_store(ctx, &location, Some(checksums)).await?;
        let name = change.path.to_string_lossy();
        let is_a_jar = name.trim_end_matches(DISABLED_SUFFIX).ends_with(".jar");
        if is_a_jar && !is_a_zip(ctx, &object.key)? {
            bail!("{url} gave something that isn't a jar");
        }
        *stored = Some(ctx.store.objects().path(&object.key));
    }

    Ok(())
}

fn bytes_to_write(contents: &FileContents) -> Result<Vec<u8>> {
    match contents {
        FileContents::Text(text) => Ok(text.clone().into_bytes()),
        FileContents::Download {
            stored: Some(stored),
            ..
        } => std::fs::read(stored).into_diagnostic(),
        FileContents::Download { url, .. } => Err(miette!("{url} was not downloaded")),
        FileContents::Digest(_) => Err(miette!("a file that wasn't read can't be written")),
    }
}

pub async fn write_pack(file: &PackFile, changes: &[FileChange]) -> Result<()> {
    if let PackFile::Instance(config) = file {
        check_game_is_closed(config)?;
    }

    match file.archive() {
        Some(archive) => write_archive(archive, changes).await,
        None => write_changes(changes).await,
    }
}

async fn is_as_before(change: &FileChange) -> Result<bool> {
    Ok(match &change.before {
        None => !change.path.try_exists().into_diagnostic()?,
        Some(FileContents::Text(text)) => {
            read_text_if_exists(&change.path).await?.as_ref() == Some(text)
        }
        Some(before) => {
            change.path.is_file()
                && *before == digest_of_file(&std::fs::read(&change.path).into_diagnostic()?)
        }
    })
}

pub async fn write_changes(changes: &[FileChange]) -> Result<()> {
    for change in changes {
        if !is_as_before(change).await? {
            return Err(SaveError::ChangedOnDisk(change.path.clone()).into());
        }
    }

    let mut staged = Vec::new();
    for change in changes {
        let Some(contents) = &change.after else {
            continue;
        };
        let destination = canonicalize_if_exists(&change.path)
            .await?
            .unwrap_or_else(|| change.path.clone());
        let mut file = StagedFile::create_beside(&destination).await?;
        file.write_all(&bytes_to_write(contents)?).await?;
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

async fn write_archive(path: &Path, changes: &[FileChange]) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let destination = canonicalize_if_exists(path)
        .await?
        .unwrap_or_else(|| path.to_owned());
    let staged = StagedFile::create_beside(&destination).await?;
    let output = staged.writer()?;
    let (archive, changes) = (path.to_owned(), changes.to_vec());
    tokio::task::spawn_blocking(move || rewrite(&archive, output, &changes))
        .await
        .into_diagnostic()??;
    staged.persist(&destination).await?;

    Ok(())
}

fn rewrite(path: &Path, output: File, changes: &[FileChange]) -> Result<()> {
    let changed_on_disk = || SaveError::ChangedOnDisk(path.to_owned());
    let mut old = ZipArchive::new(File::open(path).into_diagnostic()?).into_diagnostic()?;
    let mut wanted = BTreeMap::new();
    for change in changes {
        let name = change.path.strip_prefix(path).into_diagnostic()?;
        wanted.insert(name.to_string_lossy().into_owned(), change);
    }
    let mut new = ZipWriter::new(BufWriter::new(output));
    new.set_raw_comment(old.comment().to_vec());

    for index in 0..old.len() {
        let entry = old.by_index_raw(index).into_diagnostic()?;
        let name = entry.name().to_owned();
        let Some(change) = wanted.remove(&name) else {
            new.raw_copy_file(entry).into_diagnostic()?;
            continue;
        };
        let digest = digest_in_archive(entry.crc32(), entry.size());
        let mut options = FileOptions::default()
            .compression_method(entry.compression())
            .last_modified_time(entry.last_modified());
        if let Some(mode) = entry.unix_mode() {
            options = options.unix_permissions(mode);
        }
        drop(entry);
        let is_as_before = match &change.before {
            Some(FileContents::Text(before)) => {
                let mut text = String::new();
                old.by_index(index)
                    .into_diagnostic()?
                    .read_to_string(&mut text)
                    .into_diagnostic()?;

                text == *before
            }
            before => before.as_ref() == Some(&digest),
        };
        if !is_as_before {
            return Err(changed_on_disk().into());
        }
        if let Some(contents) = &change.after {
            new.start_file(name, options).into_diagnostic()?;
            new.write_all(&bytes_to_write(contents)?)
                .into_diagnostic()?;
        }
    }
    for (name, change) in wanted {
        if change.before.is_some() {
            return Err(changed_on_disk().into());
        }
        if let Some(contents) = &change.after {
            let options = FileOptions::default().last_modified_time(DateTime::default());
            new.start_file(name, options).into_diagnostic()?;
            new.write_all(&bytes_to_write(contents)?)
                .into_diagnostic()?;
        }
    }
    new.finish().into_diagnostic()?.flush().into_diagnostic()?;

    Ok(())
}
