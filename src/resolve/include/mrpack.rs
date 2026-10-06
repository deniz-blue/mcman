use std::io::Cursor;

use zip::ZipArchive;

use crate::{
    context::AppContext,
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        location::Location,
    },
    manifest::MrpackInclude,
    modpack::mrpack::{MrpackError, MrpackReader},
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
    include: &MrpackInclude,
    side: Option<Side>,
) -> Result<Resolved<MrpackInclude>, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, &include.location, include.checksums.as_ref()).await?;
    let archive =
        ZipArchive::new(Cursor::new(fetched.bytes.as_slice())).map_err(MrpackError::Zip)?;
    let mut pack = MrpackReader::open(archive)?;
    let downloads = pack.downloads(side)?;
    let extracted = pack
        .override_entries(side)?
        .into_iter()
        .map(|entry| {
            let bytes = pack.read_entry(&entry.name)?;

            Ok(ExtractedFile {
                entry: entry.name,
                path: entry.path,
                checksums: Checksums::of_bytes(ChecksumAlgorithm::Sha512, &bytes),
                executable: entry.executable,
            })
        })
        .collect::<Result<Vec<_>, MrpackError>>()?;

    let files = downloads
        .into_iter()
        .map(IncludedFile::Download)
        .chain(extracted.into_iter().map(IncludedFile::Extracted));

    Ok(Resolved {
        resolved: include.clone(),
        packages: include_packages(files),
    })
}
