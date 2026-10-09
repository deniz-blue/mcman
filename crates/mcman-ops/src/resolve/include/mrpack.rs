use std::io::Cursor;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
};
use mcman_model::{
    manifest::MrpackInclude,
    package::{extracted::ExtractedFile, source::download::Download},
};
use mcman_modpack::{
    mrpack::{MrpackError, MrpackFile, MrpackReader},
    Side,
};
use zip::ZipArchive;

use crate::{
    context::AppContext,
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
    let downloads = pack
        .files(side)
        .map(to_download)
        .collect::<Result<Vec<_>, _>>()?;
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

fn to_download(file: &MrpackFile) -> Result<Download, MrpackError> {
    Ok(Download {
        url: file.url()?.to_owned(),
        path: file.path.clone(),
        checksums: file.hashes.clone(),
        size: Some(file.file_size),
    })
}
