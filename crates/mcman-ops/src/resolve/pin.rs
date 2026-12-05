use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{addons::download::DownloadAddon, package::source::download::Download};
use mcman_output::TaskHandle;
use mcman_store::Store;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    package_cache::download::{download_into_store, record_stored_object},
    resolve::ProviderError,
};

pub async fn pin_download(
    http: &ClientWithMiddleware,
    store: &Store,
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
        });
    }

    let stored = match declared {
        Some(declared) => store.objects().find(declared).await?,
        None => None,
    };
    let (checksums, object) = match stored {
        Some(object) => {
            let found = store
                .objects()
                .checksum(&object.key, ChecksumAlgorithm::ALL)
                .await?;
            (found, object)
        }
        None => {
            let task = parent.task(request.path.to_string());
            download_into_store(http, store, &request.url, request.size, declared, task).await?
        }
    };
    let download = Download {
        url: request.url.clone(),
        path: request.path.clone(),
        checksums,
        size: Some(object.size),
        modrinth: None,
    };
    record_stored_object(store, &download, &object).await?;

    Ok(download)
}
