use miette::Result;

use crate::{
    context::AppContext,
    core::http::DownloadBody,
    output::{Amount, Outcome, TaskHandle},
    package::source::download::Download,
    store::StoredObject,
};

pub async fn download_object(
    ctx: &AppContext,
    download: &Download,
    parent: &TaskHandle,
) -> Result<StoredObject> {
    let task = parent.task(download.path.to_string());

    if let Some(stored) = download.find_stored_object(&ctx.store).await? {
        task.finish(Outcome::Skipped, None);
        return Ok(stored);
    }

    let (algorithm, _) = download.checksums.strongest();
    let mut body = DownloadBody::open(&ctx.http, &download.url, download.size, [algorithm]).await?;
    let mut object = ctx.store.write_object().await?;

    while let Some(chunk) = body.next_chunk().await? {
        task.set_progress(body.received(), body.total());
        object.write(&chunk).await?;
    }

    let (found, _) = body.finish()?;
    if let Some(mismatch) = download.checksums.mismatch(&download.url, &found) {
        return Err(mismatch.into());
    }

    let stored = object.finish().await?;
    download.record_stored_object(&ctx.store, &stored).await?;
    task.finish(Outcome::Downloaded, Some(Amount::Bytes(stored.size)));

    Ok(stored)
}
