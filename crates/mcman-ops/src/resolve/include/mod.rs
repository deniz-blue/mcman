use std::{collections::BTreeMap, io::Cursor};

use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    addons::PackageMeta,
    manifest::Include,
    package::{source::download::Download, ResolvedPackage},
    satisfies::LATEST,
};
use mcman_modpack::{
    mrpack::{MrpackError, MrpackReader},
    packweave::{pack::NO_LOADER, PackweaveManifest, PackweavePackReader},
    packwiz::PackwizPackReader,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError, Resolved},
};

mod curseforge;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;

pub async fn resolve_include(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    side: Side,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<Include>, ProviderError> {
    Ok(match include {
        Include::Mrpack(inner) => mrpack::resolve(ctx, manifest, inner, side, this_run)
            .await?
            .map(Include::Mrpack),
        Include::Packwiz(inner) => packwiz::resolve(ctx, manifest, inner, side, parent)
            .await?
            .map(Include::Packwiz),
        Include::Packweave(inner) => {
            packweave::resolve(ctx, manifest, inner, side, this_run, parent)
                .await?
                .map(Include::Packweave)
        }
    })
}

struct IncludedDownload {
    download: Download,
    side: Side,
}

impl From<IncludedDownload> for ResolvedPackage {
    fn from(included: IncludedDownload) -> Self {
        Self {
            meta: PackageMeta {
                side: included.side,
                ..PackageMeta::default()
            },
            ..Self::from(included.download)
        }
    }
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
        Include::Packweave(_) => {
            let reader = PackweavePackReader::parse(fetched.location, &fetched.bytes)?;

            packweave_header(reader.manifest())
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

fn packweave_header(pack: &PackweaveManifest) -> PackHeader {
    let mut loader_versions = BTreeMap::from([("minecraft".to_owned(), pack.minecraft.clone())]);
    if pack.loader != NO_LOADER {
        let version = pack.loader_version.clone();
        loader_versions.insert(
            pack.loader.clone(),
            version.unwrap_or_else(|| LATEST.to_owned()),
        );
    }

    PackHeader {
        name: pack.name.clone(),
        version: Some(pack.version.clone()),
        loader_versions,
    }
}

fn folder_of(pack: &str) -> String {
    match pack.rsplit_once('/') {
        Some((folder, _)) => folder.to_owned(),
        None => String::new(),
    }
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
