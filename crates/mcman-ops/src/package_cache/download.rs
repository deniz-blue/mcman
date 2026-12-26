use std::io::Read;

use mcman_io::{
    checksum::{ChecksumAlgorithm, ChecksumHasher, Checksums},
    http::{DownloadBody, DownloadError},
    location::{Location, LocationError},
};
use mcman_model::package::{source::download::Download, ResolvedPackage, ResolvedPackageHash};
use mcman_output::{Amount, Outcome, TaskHandle};
use mcman_store::{ObjectKey, Store, StoreError, StoredObject};
use miette::{Diagnostic, Result};
use reqwest_middleware::ClientWithMiddleware;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio_util::io::InspectWriter;

use crate::{context::AppContext, package_cache::ObjectFile, resolve::addon::spigot};

const ZIP_START: &[u8] = b"PK";

pub(crate) fn is_a_zip(ctx: &AppContext, key: &ObjectKey) -> Result<bool, StoreError> {
    let mut start = [0; ZIP_START.len()];
    let mut file = ctx.store.objects().open(key)?;

    Ok(file.read_exact(&mut start).is_ok() && start == ZIP_START)
}

#[derive(Debug, Error, Diagnostic)]
pub enum StoreDownloadError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Download(#[from] DownloadError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Location(#[from] Box<LocationError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Store(#[from] StoreError),
}

impl From<LocationError> for StoreDownloadError {
    fn from(error: LocationError) -> Self {
        Self::Location(Box::new(error))
    }
}

pub async fn download_object(
    ctx: &AppContext,
    download: &Download,
    parent: &TaskHandle,
) -> Result<StoredObject> {
    let task = parent.task(download.path.to_string());

    if let Some(stored) = find_stored_object(&ctx.store, download).await? {
        task.finish(Outcome::Skipped, None);
        return Ok(stored);
    }

    let fetched = download_into_store(
        &ctx.http,
        &ctx.store,
        &download.url,
        download.size,
        Some(&download.checksums),
        task,
    )
    .await;
    let (_, stored) = match fetched {
        Ok(fetched) => fetched,
        Err(error) => return Err(spigot::explain(ctx, download, error).await),
    };
    record_stored_object(&ctx.store, download, &stored).await?;

    Ok(stored)
}

pub async fn download_into_store(
    http: &ClientWithMiddleware,
    store: &Store,
    url: &str,
    size: Option<u64>,
    expected: Option<&Checksums>,
    task: TaskHandle,
) -> Result<(Checksums, StoredObject), StoreDownloadError> {
    let mut body = DownloadBody::open(http, url, size, expected).await?;
    let mut object = store.objects().write()?;

    while let Some(chunk) = body.next_chunk().await? {
        task.set_progress(body.received(), body.total());
        object.write_all(&chunk).await.map_err(StoreError::Write)?;
    }

    let downloaded = body.finish()?;
    let stored = object.finish().await?;
    task.finish(Outcome::Downloaded, Some(Amount::Bytes(stored.size)));

    Ok((downloaded.checksums, stored))
}

pub async fn find_or_copy_into_store(
    ctx: &AppContext,
    location: &Location,
    expected: Option<&Checksums>,
) -> Result<StoredObject, StoreDownloadError> {
    if let Some(expected) = expected {
        if let Some(stored) = ctx.store.objects().find(expected).await? {
            return Ok(stored);
        }
    }

    let (_, stored) = copy_into_store(ctx, location, expected).await?;
    Ok(stored)
}

pub async fn copy_into_store(
    ctx: &AppContext,
    location: &Location,
    expected: Option<&Checksums>,
) -> Result<(Checksums, StoredObject), StoreDownloadError> {
    let object = ctx.store.objects().write()?;
    let mut object = match expected {
        Some(expected) => object.expect(location, expected),
        None => object,
    };
    let mut sha512 = ChecksumHasher::new([ChecksumAlgorithm::Sha512]);
    let mut inspected = InspectWriter::new(&mut object, |bytes| sha512.update(bytes));
    location.copy_to(&ctx.http, &mut inspected).await?;

    let (checksums, stored) = (sha512.finish(), object.finish().await?);
    ctx.store
        .objects()
        .record_checksums(&stored, &checksums)
        .await?;

    Ok((checksums, stored))
}

pub(crate) async fn find_stored_object(
    store: &Store,
    download: &Download,
) -> Result<Option<StoredObject>, StoreError> {
    let Some(objects) = store
        .packages()
        .read_record::<Vec<ObjectFile>>(&package_id(download).0)
        .await?
    else {
        return Ok(None);
    };
    let [file] = objects.as_slice() else {
        return Ok(None);
    };

    if !store.objects().exists(&file.object.key).await? {
        return Ok(None);
    }

    Ok(Some(file.object.clone()))
}

pub async fn record_stored_object(
    store: &Store,
    download: &Download,
    object: &StoredObject,
) -> Result<(), StoreError> {
    let file = ObjectFile {
        path: download.path.clone(),
        object: object.clone(),
        executable: false,
    };
    let sha512 = download.checksums.get(ChecksumAlgorithm::Sha512);
    if let (Some(origin), Some(sha512)) = (&download.modrinth, sha512) {
        let version = (&origin.project_id, &origin.version_id);
        store
            .packages()
            .write_record_of_file(sha512, &version)
            .await?;
    }

    store
        .packages()
        .write_record(&package_id(download).0, &[file])
        .await
}

fn package_id(download: &Download) -> ResolvedPackageHash {
    ResolvedPackage::from(download.clone()).id()
}
