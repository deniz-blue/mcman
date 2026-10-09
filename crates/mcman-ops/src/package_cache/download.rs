use mcman_io::{
    checksum::Checksums,
    http::{DownloadBody, DownloadError},
};
use mcman_model::package::{source::download::Download, Package, PackageId};
use mcman_output::{Amount, Outcome, TaskHandle};
use mcman_store::{Store, StoreError, StoredObject};
use miette::{Diagnostic, Result};
use reqwest_middleware::ClientWithMiddleware;
use thiserror::Error;

use crate::{context::AppContext, package_cache::ObjectFile};

#[derive(Debug, Error, Diagnostic)]
pub enum StoreDownloadError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Download(#[from] DownloadError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Store(#[from] StoreError),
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

    let (_, stored) = download_into_store(
        &ctx.http,
        &ctx.store,
        &download.url,
        download.size,
        Some(&download.checksums),
        task,
    )
    .await?;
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
    let mut object = store.objects().write().await?;

    while let Some(chunk) = body.next_chunk().await? {
        task.set_progress(body.received(), body.total());
        object.write(&chunk).await?;
    }

    let (checksums, _) = body.finish()?;
    let stored = object.finish().await?;
    task.finish(Outcome::Downloaded, Some(Amount::Bytes(stored.size)));

    Ok((checksums, stored))
}

async fn find_stored_object(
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

    store
        .packages()
        .write_record(&package_id(download).0, &[file])
        .await
}

fn package_id(download: &Download) -> PackageId {
    Package::from(download.clone()).id()
}
