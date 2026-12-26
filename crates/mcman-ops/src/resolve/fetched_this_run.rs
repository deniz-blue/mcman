use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex, PoisonError},
};

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
};
use mcman_model::{addons::download::DownloadAddon, package::source::download::Download};
use mcman_output::TaskHandle;
use mcman_store::StoredObject;
use tokio::sync::OnceCell;

use crate::{
    context::AppContext,
    package_cache::download::{
        copy_into_store, download_into_store, record_stored_object, StoreDownloadError,
    },
    resolve::ProviderError,
};

type CopyRequest = (Location, Option<Checksums>);
type DownloadRequest = (String, Option<Checksums>, Option<u64>);
type Fetched = (Checksums, StoredObject);
type FetchedOnce<K> = Mutex<HashMap<K, Arc<OnceCell<Fetched>>>>;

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
    ) -> Result<Fetched, StoreDownloadError> {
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
    ) -> Result<Download, ProviderError> {
        let declared = request.checksums.as_ref();
        if let Some(complete) = declared.filter(|declared| declared.has_every_algorithm()) {
            return Ok(Download {
                url: request.url.clone(),
                path: request.path.clone(),
                checksums: complete.clone(),
                size: request.size,
                modrinth: None,
                curseforge: None,
            });
        }

        Ok(self.fetch_download(ctx, request, parent).await?.0)
    }

    pub async fn fetch_download(
        &self,
        ctx: &AppContext,
        request: &DownloadAddon,
        parent: &TaskHandle,
    ) -> Result<(Download, StoredObject), ProviderError> {
        let key = (request.url.clone(), request.checksums.clone(), request.size);
        let cell = cell_of(&self.downloads, key);
        let (checksums, object) = cell
            .get_or_try_init(|| find_or_download(ctx, request, parent))
            .await?;
        let download = Download {
            url: request.url.clone(),
            path: request.path.clone(),
            checksums: checksums.clone(),
            size: Some(object.size),
            modrinth: None,
            curseforge: None,
        };
        record_stored_object(&ctx.store, &download, object).await?;

        Ok((download, object.clone()))
    }
}

fn cell_of<K: Eq + Hash>(fetched: &FetchedOnce<K>, request: K) -> Arc<OnceCell<Fetched>> {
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
) -> Result<Fetched, ProviderError> {
    let declared = request.checksums.as_ref();
    let stored = match declared {
        Some(declared) => ctx.store.objects().find(declared).await?,
        None => None,
    };

    Ok(match stored {
        Some(object) => {
            let found = ctx
                .store
                .objects()
                .checksum(&object.key, ChecksumAlgorithm::ALL)
                .await?;
            (found, object)
        }
        None => {
            let task = parent.task(request.path.to_string());
            download_into_store(
                &ctx.http,
                &ctx.store,
                &request.url,
                request.size,
                declared,
                task,
            )
            .await?
        }
    })
}
