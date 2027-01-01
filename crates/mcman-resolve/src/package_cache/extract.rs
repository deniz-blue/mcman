use std::io;

use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::lockfile::File;
use mcman_output::{Amount, Outcome, TaskHandle};
use mcman_store::ObjectStore;
use miette::{miette, IntoDiagnostic, Result, WrapErr};
use tokio::runtime::Handle;
use tokio_util::io::SyncIoBridge;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    package_cache::{download::find_or_copy_into_store, object_file::ObjectFile},
};

pub(crate) async fn extract_files(
    ctx: &AppContext,
    location: Location,
    checksums: Option<&Checksums>,
    files: &[File],
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let stored = find_or_copy_into_store(ctx, &location, checksums).await?;
    let objects = ctx.store.objects().clone();
    let files = files.to_vec();

    let files: Vec<ObjectFile> = tokio::task::spawn_blocking(move || {
        let mut entries = ZipArchive::new(objects.open(&stored.key)?)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not open {location}"))?;

        files
            .iter()
            .map(|file| store_entry(&objects, &mut entries, &location, file))
            .collect::<Result<_>>()
    })
    .await
    .expect("extracting should not panic")?;

    let size = files.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Extracted, Some(Amount::Bytes(size)));

    Ok(files)
}

fn store_entry(
    objects: &ObjectStore,
    entries: &mut ZipArchive<std::fs::File>,
    location: &Location,
    file: &File,
) -> Result<ObjectFile> {
    let name = file.source().to_string();
    let mut entry = entries
        .by_name(&name)
        .map_err(|_| miette!("{location} has no entry `{name}`"))?;
    let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);

    let mut bridge = SyncIoBridge::new(objects.write()?);
    io::copy(&mut entry, &mut bridge)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not read `{name}` from {location}"))?;

    Ok(ObjectFile {
        path: file.path.clone(),
        object: Handle::current().block_on(bridge.into_inner().finish())?,
        executable,
    })
}
