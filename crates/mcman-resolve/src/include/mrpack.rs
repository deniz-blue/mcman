use std::collections::HashMap;

use mcman_api::modrinth::ModrinthHashAlgorithm;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{
    addons::{download::DownloadAddon, modrinth::ModrinthAddon, AddonSource},
    lockfile::File,
};
use mcman_modpack::mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;

use crate::{
    addon::ResolveContext,
    context::AppContext,
    error::ProviderError,
    include::{from_pack, on_side, store_pack, NamedPack, ReadPack},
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
    let mut files = listed(context.app, downloads).await?;
    files.extend(extracted_files(&overrides));

    Ok(ReadPack {
        pack: vec![archive],
        files,
    })
}

fn extracted_files(overrides: &[MrpackOverrideEntry]) -> impl Iterator<Item = File> + '_ {
    [Side::Both, Side::Server, Side::Client]
        .into_iter()
        .flat_map(|side| {
            let files = overrides
                .iter()
                .filter(move |entry| entry.side == side)
                .map(|entry| (entry.name.clone(), entry.path.clone()));

            from_pack(side, files)
        })
}

struct IndexedDownload {
    download: DownloadAddon,
    side: Side,
}

/// A download from Modrinth's CDN says which version it is. The others are looked up by hash.
async fn listed(
    ctx: &AppContext,
    downloads: Vec<IndexedDownload>,
) -> Result<Vec<File>, ProviderError> {
    let sha512 = |download: &DownloadAddon| {
        let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
        sha512.map(str::to_owned)
    };
    let unnamed: Vec<String> = downloads
        .iter()
        .filter(|indexed| ModrinthAddon::of_file_url(&indexed.download.url).is_none())
        .filter_map(|indexed| sha512(&indexed.download))
        .collect();
    let by_hash: HashMap<String, ModrinthAddon> = if unnamed.is_empty() {
        HashMap::new()
    } else {
        ctx.modrinth()
            .versions_of_files(&unnamed, ModrinthHashAlgorithm::Sha512)
            .await?
            .into_iter()
            .map(|(hash, version)| {
                let addon = ModrinthAddon::new(version.project_id.to_string(), Some(version.id.0));

                (hash, addon)
            })
            .collect()
    };

    Ok(downloads
        .into_iter()
        .map(|IndexedDownload { download, side }| {
            let addon = ModrinthAddon::of_file_url(&download.url)
                .or_else(|| by_hash.get(&sha512(&download)?).cloned());

            File {
                addon: addon.map(AddonSource::Modrinth),
                meta: on_side(side),
                ..File::from(&download)
            }
        })
        .collect())
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
) -> Result<(Vec<IndexedDownload>, Vec<MrpackOverrideEntry>), ProviderError> {
    let mut pack = MrpackReader::open(objects.open(key)?)?;
    let downloads = pack
        .files(Side::Both)
        .map(|file| {
            Ok(IndexedDownload {
                download: to_download(file)?,
                side: file.side(),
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
