use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex, PoisonError},
};

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
};
use mcman_model::addons::download::DownloadAddon;
use mcman_output::TaskHandle;
use mcman_store::StoredObject;
use tokio::sync::OnceCell;

use crate::{
    context::AppContext,
    error::ProviderError,
    package_cache::download::{
        copy_into_store, download_into_store, record_stored_object, StoreDownloadError,
    },
};

type CopyRequest = (Location, Option<Checksums>);
type DownloadRequest = (String, Option<Checksums>, Option<u64>);
pub type ChecksummedObject = (Checksums, StoredObject);
pub(crate) type FetchedOnce<K, V = ChecksummedObject> = Mutex<HashMap<K, Arc<OnceCell<V>>>>;

#[derive(Debug, Default)]
pub struct FetchedThisRun {
    copies: FetchedOnce<CopyRequest>,
    downloads: FetchedOnce<DownloadRequest>,
}

impl FetchedThisRun {
    pub async fn copy_into_store(
        &self,
        ctx: &AppContext,
        location: &Location,
        expected: Option<&Checksums>,
    ) -> Result<ChecksummedObject, StoreDownloadError> {
        cell_of(&self.copies, (location.clone(), expected.cloned()))
            .get_or_try_init(|| copy_into_store(ctx, location, expected))
            .await
            .cloned()
    }

    pub async fn pin_download(
        &self,
        ctx: &AppContext,
        request: &DownloadAddon,
        parent: &TaskHandle,
    ) -> Result<DownloadAddon, ProviderError> {
        let declared = request.checksums.as_ref();
        if declared.is_some_and(Checksums::has_every_algorithm) {
            return Ok(request.clone());
        }

        Ok(self.fetch_download(ctx, request, parent).await?.0)
    }

    pub async fn fetch_download(
        &self,
        ctx: &AppContext,
        request: &DownloadAddon,
        parent: &TaskHandle,
    ) -> Result<(DownloadAddon, StoredObject), ProviderError> {
        let key = (request.url.clone(), request.checksums.clone(), request.size);
        let cell = cell_of(&self.downloads, key);
        let (checksums, object) = cell
            .get_or_try_init(|| find_or_download(ctx, request, parent))
            .await?;
        let download = DownloadAddon {
            checksums: Some(checksums.clone()),
            size: Some(object.size),
            ..request.clone()
        };
        record_stored_object(&ctx.store, &download, object).await?;

        Ok((download, object.clone()))
    }
}

pub(crate) fn cell_of<K: Eq + Hash, V>(
    fetched: &FetchedOnce<K, V>,
    request: K,
) -> Arc<OnceCell<V>> {
    fetched
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(request)
        .or_default()
        .clone()
}

async fn find_or_download(
    ctx: &AppContext,
    request: &DownloadAddon,
    parent: &TaskHandle,
) -> Result<ChecksummedObject, ProviderError> {
    let declared = request.checksums.as_ref();
    let stored = match declared {
        Some(declared) => ctx.store.objects().find(declared).await?,
        None => None,
    };

    Ok(if let Some(object) = stored {
        let found = ctx
            .store
            .objects()
            .checksum(&object.key, ChecksumAlgorithm::ALL)
            .await?;
        (found, object)
    } else {
        let task = parent.task(request.path.to_string());
        download_into_store(ctx, &request.url, request.size, declared, task).await?
    })
}
