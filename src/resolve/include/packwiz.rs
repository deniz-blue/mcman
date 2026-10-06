use futures::{stream, StreamExt, TryStreamExt};

use crate::{
    context::{AppContext, CONCURRENCY},
    core::location::Location,
    manifest::PackwizInclude,
    modpack::packwiz::{PackwizEntry, PackwizPackReader},
    output::{Outcome, TaskHandle},
    package::extracted::ExtractedFile,
    platform::Side,
    resolve::{
        include::{fetch_pack, include_packages, IncludedFile},
        ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    manifest: &Location,
    include: &PackwizInclude,
    side: Option<Side>,
    parent: &TaskHandle,
) -> Result<Resolved<PackwizInclude>, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, &include.location, include.checksums.as_ref()).await?;
    let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
    let index = reader.fetch_index(&ctx.cached_http).await?;

    let files: Vec<Option<IncludedFile>> = stream::iter(index.entries())
        .map(|entry| resolve_entry(ctx, entry, side, parent))
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    Ok(Resolved {
        resolved: include.clone(),
        packages: include_packages(files.into_iter().flatten()),
    })
}

async fn resolve_entry(
    ctx: &AppContext,
    entry: PackwizEntry<'_>,
    side: Option<Side>,
    parent: &TaskHandle,
) -> Result<Option<IncludedFile>, ProviderError> {
    let path = entry.path();

    if !entry.is_metafile() {
        return Ok(Some(IncludedFile::Extracted(ExtractedFile {
            entry: entry.path_from_pack(),
            path: path.clone(),
            checksums: entry.checksums()?,
            executable: false,
        })));
    }

    let task = parent.task(path.to_string());
    let metafile = entry.read_metafile(&ctx.cached_http).await?;
    task.finish(Outcome::Fetched, None);

    if !side.is_none_or(|side| metafile.supports(side)) {
        return Ok(None);
    }

    Ok(Some(IncludedFile::Download(metafile.to_download(path)?)))
}
