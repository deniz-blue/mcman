use std::{collections::HashSet, path::Path};

use mcman_io::{
    fs::{make_executable, remove_directory_if_empty, remove_file_if_exists},
    relative_path::RelativePath,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::Result;

use crate::install::installed::InstalledTarget;
use crate::install::path_content::PathContent;
use crate::install::seen_files::SeenFiles;
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

pub mod blacklist;
pub mod installed;
pub(crate) mod path_content;
pub mod seen_files;

pub struct LocalFolder<'a> {
    pub root: &'a Path,
    pub seen: &'a SeenFiles,
}

pub enum PutAction {
    AlreadyThere,
    Write,
    Keep,
}

#[derive(Clone, Copy)]
pub(crate) struct Replaceable<'a> {
    pub recorded: &'a [ObjectFile],
    pub overwritten: &'a HashSet<RelativePath>,
}

impl Replaceable<'_> {
    pub fn put_action(self, found: &PathContent, wanted: &ObjectFile) -> PutAction {
        if found.is_installed(wanted) {
            return PutAction::AlreadyThere;
        }

        let replaceable = *found == PathContent::Missing
            || found.holds(&wanted.object.key)
            || holds_recorded(found, &wanted.path, self.recorded)
            || (self.overwritten.contains(&wanted.path) && *found != PathContent::NotAFile);

        if replaceable {
            PutAction::Write
        } else {
            PutAction::Keep
        }
    }
}

pub(crate) fn holds_recorded(
    found: &PathContent,
    path: &RelativePath,
    recorded: &[ObjectFile],
) -> bool {
    recorded
        .iter()
        .any(|recorded| recorded.path == *path && found.holds(&recorded.object.key))
}

pub(crate) async fn copy_files(
    ctx: &AppContext,
    target: &InstalledTarget,
    folder: &LocalFolder<'_>,
    replaceable: Replaceable<'_>,
    parent: &TaskHandle,
) -> Result<()> {
    for file in &target.files {
        let destination = folder.root.join(&file.path);
        let found = folder.seen.content(&destination).await?;

        match replaceable.put_action(&found, file) {
            PutAction::AlreadyThere => {}
            PutAction::Keep => report_kept(parent, &target.name, &file.path),
            PutAction::Write => {
                ctx.store
                    .objects()
                    .copy(&file.object.key, &destination)
                    .await?;
                if file.executable {
                    make_executable(&destination).await?;
                }
                folder
                    .seen
                    .remember(&destination, file.object.key.clone())
                    .await?;
            }
        }
    }

    Ok(())
}

pub async fn remove_files(
    label: &str,
    root: &Path,
    files: &[ObjectFile],
    parent: &TaskHandle,
) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }

    let task = parent.task(format!("clean {label}"));
    let mut removed = 0;

    for file in files {
        let path = root.join(&file.path);

        match PathContent::read(&path).await? {
            PathContent::Missing => {}
            found if found.holds(&file.object.key) => {
                remove_file_if_exists(&path).await?;
                removed += 1;
            }
            _ => report_kept(parent, label, &file.path),
        }
    }

    for file in files {
        if let Some(directory) = file.path.as_path().parent() {
            prune(root, directory).await;
        }
    }

    match removed {
        0 => task.finish(Outcome::Skipped, None),
        removed => task.finish(Outcome::Removed, Some(Amount::Files(removed))),
    }

    Ok(())
}

fn report_kept(parent: &TaskHandle, label: &str, path: &RelativePath) {
    parent
        .task(format!("{path} in {label} (not written by mcman)"))
        .finish(Outcome::Kept, None);
}

pub(crate) async fn prune(root: &Path, directory: &Path) {
    for parent in directory.ancestors() {
        if parent.as_os_str().is_empty() || !remove_directory_if_empty(&root.join(parent)).await {
            return;
        }
    }
}
