use std::path::PathBuf;

use futures::{stream, StreamExt, TryStreamExt};

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        location::Location,
        AppContext, CONCURRENCY,
    },
    lockfile::Artifact,
    manifest::PackwizInclude,
    modpack::packwiz::{PackwizContent, PackwizPackReader},
    output::{format_bytes, TaskHandle, FETCHED},
    package::Package,
    providers::{ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    manifest: &Location,
    include: &PackwizInclude,
    task: &TaskHandle,
) -> Result<Resolved<PackwizInclude>, ProviderError> {
    let location = manifest.join(&include.location.to_string())?;
    let reader = PackwizPackReader::open(ctx, location).await?;
    include.checksums.verify(reader.bytes())?;

    let mut checksums = Checksums::default();
    checksums.insert(
        ChecksumAlgorithm::Sha512,
        ChecksumAlgorithm::Sha512.digest(reader.bytes()),
    );

    let index = reader.fetch_index(ctx).await?;

    let read: Vec<_> = stream::iter(index.entries())
        .map(|entry| async move {
            let path = entry.path();
            let unit = task.task(path.display().to_string());
            let content = entry.read(ctx).await?;

            let read = match content {
                PackwizContent::Metafile(metafile) => {
                    let download = metafile.to_download(&path);
                    let size = download.size.map(format_bytes).unwrap_or_default();

                    unit.finish(FETCHED, path.display().to_string(), size);
                    Read::Download(download)
                }
                PackwizContent::File(bytes) => {
                    let size = format_bytes(bytes.len() as u64);
                    let artifact = store(ctx, path.clone(), bytes).await?;

                    unit.finish(FETCHED, path.display().to_string(), size);
                    Read::Artifact(artifact)
                }
            };

            Ok::<_, ProviderError>(read)
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    let mut downloads = Vec::new();
    let mut artifacts = Vec::new();

    for entry in read {
        match entry {
            Read::Download(download) => downloads.push(download),
            Read::Artifact(artifact) => artifacts.push(artifact),
        }
    }

    Ok(Resolved {
        resolved: PackwizInclude {
            location: include.location.clone(),
            checksums,
        },
        package: Package::from_downloads(downloads),
        artifacts,
    })
}

enum Read {
    Download(crate::package::source::download::Download),
    Artifact(Artifact),
}

async fn store(ctx: &AppContext, path: PathBuf, bytes: Vec<u8>) -> Result<Artifact, ProviderError> {
    let mut object = ctx.store.write_object().await?;
    object.write(&bytes).await?;

    Ok(Artifact {
        path,
        hash: object.finish().await?.to_hex(),
        size: bytes.len() as u64,
    })
}
