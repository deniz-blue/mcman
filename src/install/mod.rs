use std::path::Path;

use miette::Result;

use crate::{
    context::AppContext,
    core::{
        fs::{is_executable, metadata_if_exists, remove_directory_if_empty, remove_file_if_exists},
        relative_path::RelativePath,
    },
    output::{Amount, Outcome, TaskHandle},
    store::{ObjectFile, ObjectKey},
};

mod installed;

pub use installed::{load_installed, write_installed, InstalledTarget, InstalledTargets};

pub async fn copy_files(
    ctx: &AppContext,
    label: &str,
    root: &Path,
    files: &[ObjectFile],
    parent: &TaskHandle,
) -> Result<()> {
    let task = parent.task(label.to_owned());
    let mut copied = 0;

    for file in files {
        let destination = root.join(&file.path);

        if !is_installed(&destination, file).await? {
            ctx.store.copy_file(file, &destination).await?;
            copied += file.object.size;
        }
    }

    match copied {
        0 => task.finish(Outcome::Skipped, None),
        copied => task.finish(Outcome::Copied, Some(Amount::Bytes(copied))),
    }

    Ok(())
}

async fn is_installed(destination: &Path, file: &ObjectFile) -> Result<bool> {
    let Some(found) = metadata_if_exists(destination).await? else {
        return Ok(false);
    };

    if !found.is_file()
        || is_executable(&found) != file.executable
        || found.len() != file.object.size
    {
        return Ok(false);
    }

    Ok(ObjectKey::of_file(destination).await? == file.object.key)
}

pub async fn remove_files(
    label: &str,
    root: &Path,
    paths: &[RelativePath],
    parent: &TaskHandle,
) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }

    let task = parent.task(format!("clean {label}"));

    for path in paths {
        remove_file_if_exists(&root.join(path)).await?;
    }

    for path in paths {
        if let Some(directory) = path.as_path().parent() {
            prune(root, directory).await;
        }
    }

    task.finish(Outcome::Removed, Some(Amount::Files(paths.len())));

    Ok(())
}

async fn prune(root: &Path, directory: &Path) {
    for parent in directory.ancestors() {
        if parent.as_os_str().is_empty() || !remove_directory_if_empty(&root.join(parent)).await {
            return;
        }
    }
}
