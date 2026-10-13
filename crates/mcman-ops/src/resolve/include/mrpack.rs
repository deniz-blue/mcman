use std::io::{self, Read, Seek};

use mcman_io::{
    checksum::{ChecksumAlgorithm, ChecksumHasher},
    location::Location,
};
use mcman_model::{
    manifest::MrpackInclude,
    package::{extracted::ExtractedFile, source::download::Download},
};
use mcman_modpack::{
    mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader},
    Side,
};
use mcman_store::{ObjectKey, ObjectStore};
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{
        include::{include_packages, IncludedFile},
        CopiedLocations, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    manifest: &Location,
    include: &MrpackInclude,
    side: Option<Side>,
    copied: &CopiedLocations,
) -> Result<Resolved<MrpackInclude>, ProviderError> {
    let location = manifest.join(&include.location.to_string())?;
    let (sha512, pack) = copied
        .copy_into_store(ctx, &location, include.checksums.as_ref())
        .await?;
    let objects = ctx.store.objects().clone();
    let files = tokio::task::spawn_blocking(move || read_pack(&objects, &pack.key, side))
        .await
        .expect("reading a pack should not panic")?;
    let checksums = match include.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };

    Ok(Resolved {
        resolved: MrpackInclude {
            location: include.location.clone(),
            checksums: Some(checksums),
        },
        packages: include_packages(files),
    })
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
    side: Option<Side>,
) -> Result<Vec<IncludedFile>, ProviderError> {
    let archive = ZipArchive::new(objects.open(key)?).map_err(MrpackError::Zip)?;
    let mut pack = MrpackReader::open(archive)?;
    let downloads = pack
        .files(side)
        .map(|file| {
            Ok(IncludedFile::Download {
                download: to_download(file)?,
                only_side: file.only_side(),
            })
        })
        .collect::<Result<Vec<_>, MrpackError>>()?;
    let extracted = pack
        .override_entries(side)?
        .into_iter()
        .map(|entry| to_extracted_file(&mut pack, entry))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(downloads
        .into_iter()
        .chain(extracted.into_iter().map(IncludedFile::Extracted))
        .collect())
}

fn to_download(file: &MrpackFile) -> Result<Download, MrpackError> {
    Ok(Download {
        url: file.url()?.to_owned(),
        path: file.path.clone(),
        checksums: file.hashes.clone(),
        size: Some(file.file_size),
    })
}

fn to_extracted_file<R: Read + Seek>(
    pack: &mut MrpackReader<R>,
    entry: MrpackOverrideEntry,
) -> Result<ExtractedFile, MrpackError> {
    let mut hasher = ChecksumHasher::new([ChecksumAlgorithm::Sha512]);
    io::copy(&mut pack.entry(&entry.name)?, &mut hasher).map_err(|source| MrpackError::Read {
        name: entry.name.to_string(),
        source,
    })?;

    Ok(ExtractedFile {
        entry: entry.name,
        path: entry.path,
        checksums: hasher.finish(),
        executable: entry.executable,
    })
}
