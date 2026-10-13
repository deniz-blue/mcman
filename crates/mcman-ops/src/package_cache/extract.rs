use std::io::{self, Read, Seek};

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{manifest::Include, package::extracted::ExtractedFile};
use mcman_modpack::mrpack::{MrpackError, MrpackReader};
use mcman_output::{Amount, Outcome, TaskHandle};
use mcman_store::ObjectStore;
use miette::Result;
use tokio::runtime::Handle;
use tokio_util::io::SyncIoBridge;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    package_cache::{download::find_or_copy_into_store, ObjectFile},
};

pub(super) async fn extract_files(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    files: &[ExtractedFile],
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let pack = manifest.join(&include.location().to_string())?;
    let stored = match include {
        Include::Mrpack(_) => store_from_archive(ctx, &pack, include.checksums(), files).await?,
        Include::Packwiz(_) => store_beside_pack(ctx, &pack, files).await?,
    };
    let size = stored.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Extracted, Some(Amount::Bytes(size)));

    Ok(stored)
}

async fn store_from_archive(
    ctx: &AppContext,
    pack: &Location,
    expected: Option<&Checksums>,
    files: &[ExtractedFile],
) -> Result<Vec<ObjectFile>> {
    let archive = find_or_copy_into_store(ctx, pack, expected).await?;
    let objects = ctx.store.objects().clone();
    let (pack, files) = (pack.clone(), files.to_vec());

    tokio::task::spawn_blocking(move || {
        let archive = ZipArchive::new(objects.open(&archive.key)?).map_err(MrpackError::Zip)?;
        let mut reader = MrpackReader::open(archive)?;

        files
            .iter()
            .map(|file| store_entry(&objects, &mut reader, &pack, file))
            .collect()
    })
    .await
    .expect("extracting should not panic")
}

fn store_entry<R: Read + Seek>(
    objects: &ObjectStore,
    reader: &mut MrpackReader<R>,
    pack: &Location,
    file: &ExtractedFile,
) -> Result<ObjectFile> {
    let object = objects
        .write()?
        .expect(format!("{pack}/{}", file.entry), &file.checksums);
    let mut bridge = SyncIoBridge::new(object);
    io::copy(&mut reader.entry(&file.entry)?, &mut bridge).map_err(|source| MrpackError::Read {
        name: file.entry.to_string(),
        source,
    })?;

    Ok(ObjectFile {
        path: file.path.clone(),
        object: Handle::current().block_on(bridge.into_inner().finish())?,
        executable: file.executable,
    })
}

async fn store_beside_pack(
    ctx: &AppContext,
    pack: &Location,
    files: &[ExtractedFile],
) -> Result<Vec<ObjectFile>> {
    stream::iter(files)
        .then(|file| async move {
            let location = pack.join(&file.entry.to_string())?;

            Ok(ObjectFile {
                path: file.path.clone(),
                object: find_or_copy_into_store(ctx, &location, Some(&file.checksums)).await?,
                executable: file.executable,
            })
        })
        .try_collect()
        .await
}
