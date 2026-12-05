use mcman_io::location::Location;
use mcman_model::{
    manifest::MrpackInclude,
    package::{
        archive::Archive,
        artifact::PackageArtifact,
        recipe::BuildRecipe,
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
};
use mcman_modpack::mrpack::{MrpackError, MrpackFile, MrpackOverrideEntry, MrpackReader};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{include::IncludedDownload, CopiedLocations, ProviderError, Resolved},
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
    let (downloads, overrides) =
        tokio::task::spawn_blocking(move || read_pack(&objects, &pack.key, side))
            .await
            .expect("reading a pack should not panic")?;
    let checksums = match include.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };

    let mut packages: Vec<ResolvedPackage> = downloads.into_iter().map(Into::into).collect();
    if !overrides.is_empty() {
        packages.push(ResolvedPackage {
            inputs: vec![PinnedInput::Archive(Archive {
                location: include.location.clone(),
                checksums: checksums.clone(),
            })],
            recipe: BuildRecipe {
                build: None,
                artifacts: overrides
                    .into_iter()
                    .map(|entry| PackageArtifact {
                        from: entry.name,
                        to: Some(entry.path),
                    })
                    .collect(),
            },
            ..ResolvedPackage::default()
        });
    }

    Ok(Resolved {
        resolved: MrpackInclude {
            location: include.location.clone(),
            checksums: Some(checksums),
        },
        packages,
    })
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
    side: Option<Side>,
) -> Result<(Vec<IncludedDownload>, Vec<MrpackOverrideEntry>), ProviderError> {
    let archive = ZipArchive::new(objects.open(key)?).map_err(MrpackError::Zip)?;
    let mut pack = MrpackReader::open(archive)?;
    let downloads = pack
        .files(side)
        .map(|file| {
            Ok(IncludedDownload {
                download: to_download(file)?,
                only_side: file.only_side(),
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
    })
}
