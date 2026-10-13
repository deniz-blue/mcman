use std::{collections::BTreeMap, io::Cursor};

use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    addons::AddonMeta,
    manifest::Include,
    package::{extracted::ExtractedFile, source::download::Download, FileSource, ResolvedPackage},
    platform::Side,
};
use mcman_modpack::{
    mrpack::{MrpackError, MrpackReader},
    packwiz::PackwizPackReader,
};
use mcman_output::TaskHandle;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{CopiedLocations, ProviderError, Resolved},
};

pub mod mrpack;
pub mod packwiz;

pub async fn resolve_include(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    side: Option<Side>,
    copied: &CopiedLocations,
    parent: &TaskHandle,
) -> Result<Resolved<Include>, ProviderError> {
    let side = side.map(pack_side);

    Ok(match include {
        Include::Mrpack(inner) => mrpack::resolve(ctx, manifest, inner, side, copied)
            .await?
            .map(Include::Mrpack),
        Include::Packwiz(inner) => packwiz::resolve(ctx, manifest, inner, side, parent)
            .await?
            .map(Include::Packwiz),
    })
}

pub(crate) fn pack_side(side: Side) -> mcman_modpack::Side {
    match side {
        Side::Client => mcman_modpack::Side::Client,
        Side::Server => mcman_modpack::Side::Server,
    }
}

fn model_side(side: mcman_modpack::Side) -> Side {
    match side {
        mcman_modpack::Side::Client => Side::Client,
        mcman_modpack::Side::Server => Side::Server,
    }
}

enum IncludedFile {
    Download {
        download: Download,
        only_side: Option<mcman_modpack::Side>,
    },
    Extracted(ExtractedFile),
}

fn include_packages(files: impl IntoIterator<Item = IncludedFile>) -> Vec<ResolvedPackage> {
    let mut packages = Vec::new();
    let mut extracted = Vec::new();

    for file in files {
        match file {
            IncludedFile::Download {
                download,
                only_side,
            } => packages.push(ResolvedPackage {
                source: FileSource::Downloads(vec![download]),
                meta: AddonMeta {
                    side: only_side.map(model_side),
                    ..AddonMeta::default()
                },
            }),
            IncludedFile::Extracted(file) => extracted.push(file),
        }
    }

    if !extracted.is_empty() {
        packages.push(FileSource::ArchiveEntries(extracted).into());
    }

    packages
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackHeader {
    pub name: String,
    pub version: Option<String>,
    pub loader_versions: BTreeMap<String, String>,
}

pub async fn read_pack_header(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
) -> Result<PackHeader, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, include.location(), include.checksums()).await?;

    Ok(match include {
        Include::Packwiz(_) => {
            let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
            let pack = reader.pack();

            PackHeader {
                name: pack.name.clone(),
                version: pack.version.clone(),
                loader_versions: pack.versions.clone(),
            }
        }
        Include::Mrpack(_) => {
            let archive = ZipArchive::new(Cursor::new(fetched.bytes)).map_err(MrpackError::Zip)?;
            let index = MrpackReader::open(archive)?.index;

            PackHeader {
                name: index.name,
                version: Some(index.version_id),
                loader_versions: index.dependencies,
            }
        }
    })
}

struct FetchedPack {
    location: Location,
    bytes: Vec<u8>,
}

async fn fetch_pack(
    ctx: &AppContext,
    manifest: &Location,
    pack: &Location,
    expected: Option<&Checksums>,
) -> Result<FetchedPack, ProviderError> {
    let location = manifest.join(&pack.to_string())?;
    let bytes = location.read_bytes(&ctx.cached_http).await?;
    if let Some(expected) = expected {
        expected.verify(&location, &bytes)?;
    }

    Ok(FetchedPack { location, bytes })
}
