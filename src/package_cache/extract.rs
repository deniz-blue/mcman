use std::io::Cursor;

use futures::{stream, StreamExt, TryStreamExt};
use miette::Result;
use zip::ZipArchive;

use crate::{
    context::{AppContext, CONCURRENCY},
    core::location::Location,
    manifest::Include,
    modpack::mrpack::{MrpackError, MrpackReader},
    output::{Amount, Outcome, TaskHandle},
    package::extracted::ExtractedFile,
    store::ObjectFile,
};

struct ReadFile {
    source: String,
    bytes: Vec<u8>,
}

pub(super) async fn extract_files(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    files: &[ExtractedFile],
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let pack = manifest.join(&include.location().to_string())?;
    let read = match include {
        Include::Mrpack(_) => read_from_archive(ctx, &pack, files).await?,
        Include::Packwiz(_) => read_beside_pack(ctx, &pack, files).await?,
    };

    let stored: Vec<ObjectFile> = stream::iter(files.iter().zip(read))
        .then(|(file, read)| store_file(ctx, file, read))
        .try_collect()
        .await?;
    let size = stored.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Extracted, Some(Amount::Bytes(size)));

    Ok(stored)
}

async fn read_from_archive(
    ctx: &AppContext,
    pack: &Location,
    files: &[ExtractedFile],
) -> Result<Vec<ReadFile>> {
    let bytes = pack.read_bytes(&ctx.cached_http).await?;
    let archive = ZipArchive::new(Cursor::new(bytes)).map_err(MrpackError::Zip)?;
    let mut reader = MrpackReader::open(archive)?;

    let read = files
        .iter()
        .map(|file| {
            Ok(ReadFile {
                source: format!("{pack}/{}", file.entry),
                bytes: reader.read_entry(&file.entry)?,
            })
        })
        .collect::<Result<_, MrpackError>>()?;

    Ok(read)
}

async fn read_beside_pack(
    ctx: &AppContext,
    pack: &Location,
    files: &[ExtractedFile],
) -> Result<Vec<ReadFile>> {
    stream::iter(files)
        .map(|file| async move {
            let location = pack.join(&file.entry.to_string())?;
            let bytes = location.read_bytes(&ctx.cached_http).await?;

            Ok(ReadFile {
                source: location.to_string(),
                bytes,
            })
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await
}

async fn store_file(ctx: &AppContext, file: &ExtractedFile, read: ReadFile) -> Result<ObjectFile> {
    file.checksums.verify(read.source, &read.bytes)?;

    Ok(ObjectFile {
        path: file.path.clone(),
        object: ctx.store.put_bytes(&read.bytes).await?,
        executable: file.executable,
    })
}
