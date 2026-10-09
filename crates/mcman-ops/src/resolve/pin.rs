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
    if let Some(checksums) = &request.checksums {
        return Ok(Download {
            url: request.url.clone(),
            path: request.path.clone(),
            checksums: checksums.clone(),
            size: request.size,
        });
    }

    let task = parent.task(request.path.to_string());
    let (checksums, object) =
        download_into_store(http, store, &request.url, request.size, None, task).await?;
    let download = Download {
        url: request.url.clone(),
        path: request.path.clone(),
        checksums,
        size: Some(object.size),
    };
    record_stored_object(store, &download, &object).await?;

    Ok(download)
}
