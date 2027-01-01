use mcman_model::{
    addons::download::DownloadAddon,
    package::{archive::Archive, ResolvedPackage},
};
use mcman_modpack::mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;

use crate::{
    addon::ResolveContext,
    error::ProviderError,
    include::{extracted, store_pack, IncludedDownload, NamedPack, ReadPack},
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
) -> Result<ReadPack, ProviderError> {
    let (key, archive) = store_pack(context, pack).await?;
    let objects = context.app.store.objects().clone();
    let (downloads, overrides) = tokio::task::spawn_blocking(move || read_pack(&objects, &key))
        .await
        .expect("reading a pack should not panic")?;
    let packages = downloads
        .into_iter()
        .map(Into::into)
        .chain(extracted_packages(&archive, &overrides))
        .collect();

    Ok(ReadPack {
        checksums: Some(archive.checksums),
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
) -> Result<(Vec<IncludedDownload>, Vec<MrpackOverrideEntry>), ProviderError> {
    let mut pack = MrpackReader::open(objects.open(key)?)?;
    let downloads = pack
        .files(Side::Both)
        .map(|file| {
            Ok(IncludedDownload {
                download: to_download(file)?,
                side: file.side(),
                source: None,
            })
        })
        .collect::<Result<Vec<_>, MrpackError>>()?;
    let overrides = pack.override_entries(Side::Both)?;

    Ok((downloads, overrides))
}

fn to_download(file: &MrpackFile) -> Result<DownloadAddon, MrpackError> {
    Ok(DownloadAddon {
        url: file.url()?.to_owned(),
        path: file.path.clone(),
        checksums: Some(file.hashes.clone()),
        size: Some(file.file_size),
    })
}
