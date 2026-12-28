use mcman_model::package::{archive::Archive, source::download::Download, ResolvedPackage};
use mcman_modpack::mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;
use zip::ZipArchive;

use crate::resolve::{
    addon::ResolveContext,
    include::{extracted, store_pack, IncludedDownload, NamedPack, ReadPack},
    ProviderError,
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
    side: Side,
) -> Result<ReadPack, ProviderError> {
    let (key, archive) = store_pack(context, pack).await?;
    let objects = context.app.store.objects().clone();
    let (downloads, overrides) =
        tokio::task::spawn_blocking(move || read_pack(&objects, &key, side))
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
