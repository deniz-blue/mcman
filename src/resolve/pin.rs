use reqwest_middleware::ClientWithMiddleware;

use crate::{
    addons::download::DownloadAddon,
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        http::DownloadBody,
    },
    output::{Amount, Outcome, TaskHandle},
    package::source::download::Download,
    resolve::ProviderError,
    store::{Store, StoredObject},
};

pub async fn pin_download(
    http: &ClientWithMiddleware,
    store: &Store,
    request: &DownloadAddon,
    parent: &TaskHandle,
) -> Result<Download, ProviderError> {
    if let Some(checksums) = &request.checksums {
        return Ok(Download {
            url: request.url.clone(),
            path: request.path.clone(),
            checksums: checksums.clone(),
            size: request.size,
        });
    }

    let (checksums, object) = download_into_store(http, store, request, parent).await?;
    let download = Download {
        url: request.url.clone(),
        path: request.path.clone(),
        checksums,
        size: Some(object.size),
    };
    download.record_stored_object(store, &object).await?;

    Ok(download)
}

async fn download_into_store(
    http: &ClientWithMiddleware,
    store: &Store,
    request: &DownloadAddon,
    parent: &TaskHandle,
) -> Result<(Checksums, StoredObject), ProviderError> {
    let task = parent.task(request.path.to_string());
    let mut body =
        DownloadBody::open(http, &request.url, request.size, ChecksumAlgorithm::ALL).await?;
    let mut object = store.write_object().await?;

    while let Some(chunk) = body.next_chunk().await? {
        task.set_progress(body.received(), body.total());
        object.write(&chunk).await?;
    }

    let (checksums, _) = body.finish()?;
    let stored = object.finish().await?;
    task.finish(Outcome::Downloaded, Some(Amount::Bytes(stored.size)));

    Ok((checksums, stored))
}
