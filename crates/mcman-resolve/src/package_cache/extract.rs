use std::io;

use mcman_io::location::Location;
use mcman_model::package::{archive::Archive, artifact::PackageArtifact};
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

pub(crate) async fn extract_artifacts(
    ctx: &AppContext,
    manifest: &Location,
    archive: &Archive,
    artifacts: &[PackageArtifact],
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let location = manifest.join(&archive.location.to_string())?;
    let stored = find_or_copy_into_store(ctx, &location, Some(&archive.checksums)).await?;
    let objects = ctx.store.objects().clone();
    let artifacts = artifacts.to_vec();

    let files: Vec<ObjectFile> = tokio::task::spawn_blocking(move || {
        let mut entries = ZipArchive::new(objects.open(&stored.key)?)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not open {location}"))?;

        artifacts
            .iter()
            .map(|artifact| store_entry(&objects, &mut entries, &location, artifact))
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
    artifact: &PackageArtifact,
) -> Result<ObjectFile> {
    let name = artifact.from.to_string();
    let mut entry = entries
        .by_name(&name)
        .map_err(|_| miette!("{location} has no entry `{name}`"))?;
    let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);

    let mut bridge = SyncIoBridge::new(objects.write()?);
    io::copy(&mut entry, &mut bridge)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not read `{name}` from {location}"))?;

    Ok(ObjectFile {
        path: artifact.destination(),
        object: Handle::current().block_on(bridge.into_inner().finish())?,
        executable,
    })
}
