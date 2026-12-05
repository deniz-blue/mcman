use std::{collections::BTreeMap, io::Cursor};

use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    addons::AddonMeta,
    manifest::Include,
    package::{source::download::Download, ResolvedPackage},
};
use mcman_modpack::{
    mrpack::{MrpackError, MrpackReader},
    packwiz::PackwizPackReader,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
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
    Ok(match include {
        Include::Mrpack(inner) => mrpack::resolve(ctx, manifest, inner, side, copied)
            .await?
            .map(Include::Mrpack),
        Include::Packwiz(inner) => packwiz::resolve(ctx, manifest, inner, side, parent)
            .await?
            .map(Include::Packwiz),
    })
}

struct IncludedDownload {
    download: Download,
    only_side: Option<Side>,
}

impl From<IncludedDownload> for ResolvedPackage {
    fn from(included: IncludedDownload) -> Self {
        Self {
            meta: AddonMeta {
                side: included.only_side,
                ..AddonMeta::default()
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
