use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    manifest::Include,
    package::{extracted::ExtractedFile, source::download::Download, Package},
    platform::Side,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{ProviderError, Resolved},
};

pub mod mrpack;
pub mod packwiz;

pub async fn resolve_include(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    side: Option<Side>,
    parent: &TaskHandle,
) -> Result<Resolved<Include>, ProviderError> {
    let side = side.map(pack_side);

    Ok(match include {
        Include::Mrpack(inner) => mrpack::resolve(ctx, manifest, inner, side)
            .await?
            .map(Include::Mrpack),
        Include::Packwiz(inner) => packwiz::resolve(ctx, manifest, inner, side, parent)
            .await?
            .map(Include::Packwiz),
    })
}

fn pack_side(side: Side) -> mcman_modpack::Side {
    match side {
        Side::Client => mcman_modpack::Side::Client,
        Side::Server => mcman_modpack::Side::Server,
    }
}

enum IncludedFile {
    Download(Download),
    Extracted(ExtractedFile),
}

fn include_packages(files: impl IntoIterator<Item = IncludedFile>) -> Vec<Package> {
    let mut packages = Vec::new();
    let mut extracted = Vec::new();

    for file in files {
        match file {
            IncludedFile::Download(download) => packages.push(Package::from(download)),
            IncludedFile::Extracted(file) => extracted.push(file),
        }
    }

    if !extracted.is_empty() {
        packages.push(Package::Extracted(extracted));
    }

    packages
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
