use std::{collections::HashSet, path::Path};

use mcman_io::{
    fs::{make_executable, remove_directory_if_empty, remove_file_if_exists},
    relative_path::RelativePath,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::Result;

use crate::{context::AppContext, package_cache::ObjectFile};

mod blacklist;
mod installed;
mod path_content;

pub use blacklist::Blacklist;
pub use installed::{
    load_installed, write_installed, HashedFile, InstalledTarget, InstalledTargets, PickedInstance,
    StateFileError, STATE_FILE_NAME,
};
pub(crate) use path_content::PathContent;

pub async fn copy_files(
    ctx: &AppContext,
    label: &str,
    root: &Path,
    files: &[ObjectFile],
    recorded: &[ObjectFile],
    overwritten: &HashSet<RelativePath>,
    parent: &TaskHandle,
) -> Result<()> {
    let task = parent.task(label.to_owned());
    let mut copied = 0;

    for file in files {
        let destination = root.join(&file.path);
        let found = PathContent::read(&destination).await?;

        if found.is_installed(file) {
            continue;
        }

        let previous = recorded.iter().find(|recorded| recorded.path == file.path);
        let replaceable = found == PathContent::Missing
            || found.holds(&file.object.key)
            || previous.is_some_and(|previous| found.holds(&previous.object.key))
            || (overwritten.contains(&file.path) && found != PathContent::NotAFile);

        if replaceable {
            ctx.store
                .objects()
                .copy(&file.object.key, &destination)
                .await?;
            if file.executable {
                make_executable(&destination).await?;
            }
            copied += file.object.size;
        } else {
            report_kept(parent, label, &file.path);
        }
    }

    match copied {
        0 => task.finish(Outcome::Skipped, None),
        copied => task.finish(Outcome::Copied, Some(Amount::Bytes(copied))),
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
