use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::package::{archive::Archive, source::download::Download, ResolvedPackage};
use mcman_modpack::mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{
        include::{extracted, IncludedDownload, ReadPack},
        FetchedThisRun, ProviderError,
    },
};

pub(super) async fn read(
    ctx: &AppContext,
    manifest: &Location,
    named: &Location,
    expected: Option<&Checksums>,
    side: Side,
    this_run: &FetchedThisRun,
) -> Result<ReadPack, ProviderError> {
    let location = manifest.join(&named.to_string())?;
    let (sha512, pack) = this_run.copy_into_store(ctx, &location, expected).await?;
    let objects = ctx.store.objects().clone();
    let (downloads, overrides) =
        tokio::task::spawn_blocking(move || read_pack(&objects, &pack.key, side))
            .await
            .expect("reading a pack should not panic")?;
    let checksums = match expected.cloned() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };

    let archive = Archive {
        location: named.clone(),
        checksums: checksums.clone(),
    };
    let packages = downloads
        .into_iter()
        .map(Into::into)
        .chain(extracted_packages(&archive, &overrides))
        .collect();

    Ok(ReadPack {
        checksums: Some(checksums),
        packages,
    })
}

fn extracted_packages(
    archive: &Archive,
    overrides: &[MrpackOverrideEntry],
) -> Vec<ResolvedPackage> {
    [Side::Both, Side::Server, Side::Client]
        .into_iter()
        .filter_map(|side| {
            let files = overrides
                .iter()
                .filter(|entry| entry.side == side)
                .map(|entry| (entry.name.clone(), entry.path.clone()));

            extracted(archive, side, files)
        })
        .collect()
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
    side: Side,
) -> Result<(Vec<IncludedDownload>, Vec<MrpackOverrideEntry>), ProviderError> {
    let archive = ZipArchive::new(objects.open(key)?).map_err(MrpackError::Zip)?;
    let mut pack = MrpackReader::open(archive)?;
    let downloads = pack
        .files(side)
        .map(|file| {
            Ok(IncludedDownload {
                download: to_download(file)?,
                side: file.side(),
            })
        })
        .collect::<Result<Vec<_>, MrpackError>>()?;
    let overrides = pack.override_entries(side)?;

    Ok((downloads, overrides))
}

fn to_download(file: &MrpackFile) -> Result<Download, MrpackError> {
    Ok(Download {
        url: file.url()?.to_owned(),
        path: file.path.clone(),
        checksums: file.hashes.clone(),
        size: Some(file.file_size),
        modrinth: None,
        curseforge: None,
    })
}
