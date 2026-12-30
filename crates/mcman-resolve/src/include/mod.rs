use std::io::Cursor;

use mcman_api::{
    curseforge::CurseForgeClass,
    modrinth::{ModrinthProjectId, ModrinthProjectType},
};
use mcman_io::{checksum::Checksums, location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource, PackageMeta},
    manifest::{EntryNodeKind, Include, IncludedFrom, IncludedPack, PackFormat},
    package::{
        archive::Archive,
        artifact::PackageArtifact,
        recipe::BuildRecipe,
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
};
use mcman_modpack::{
    curseforge::CurseForgeReader,
    mrpack::MrpackReader,
    packweave::{PackweaveManifest, PackweavePackReader},
    packwiz::PackwizPackReader,
};
use mcman_store::ObjectKey;
use mcman_types::Side;

use crate::{
    addon::{curseforge::find_project, ResolveAddon, ResolveContext},
    context::AppContext,
    error::ProviderError,
    include::details::PackDetails,
    Resolved,
};
use mcman_modpack::kind::ModpackKind;

mod curseforge;
pub mod curseforge_zip;
pub mod details;
mod exclude;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;

pub async fn resolve_include(
    context: &ResolveContext<'_>,
    include: &Include,
    side: Side,
) -> Result<Resolved<Include>, ProviderError> {
    let ctx = context.app;
    let pack = include.pack();
    let kind = include.kind();
    let named = match &pack.from {
        IncludedFrom::Location(location) => NamedPack {
            location: location.clone(),
            checksums: pack.checksums.clone(),
            from: pack.from.clone(),
        },
        IncludedFrom::Use(source) => used_pack(context, source, pack.checksums.clone()).await?,
    };
    let read_side = if pack.excludes.is_empty() {
        side
    } else {
        Side::Both
    };
    let read = match kind {
        PackFormat::Mrpack => mrpack::read(context, &named, read_side).await,
        PackFormat::CurseForge => curseforge_zip::read(context, &named).await,
        PackFormat::Packwiz => packwiz::read(context, &named, read_side).await,
        PackFormat::Packweave => packweave::read(context, &named, read_side).await,
    };
    let mut read = match read {
        Ok(read) => read,
        Err(error) => {
            let other = another_format(context, &named.location, kind).await;
            return Err(other.unwrap_or(error));
        }
    };

    if !pack.excludes.is_empty() {
        read.packages = exclude::leave_out(ctx, kind, read.packages, &pack.excludes).await?;
        read.packages
            .retain(|package| package.meta.side.overlaps(side));
    }
    let resolved = kind.holding(IncludedPack {
        from: named.from,
        checksums: read.checksums,
        excludes: pack.excludes.clone(),
    });

    Ok(Resolved {
        resolved,
        packages: read.packages,
        version_number: None,
    })
}

struct ReadPack {
    checksums: Option<Checksums>,
    packages: Vec<ResolvedPackage>,
}

struct NamedPack {
    location: Location,
    checksums: Option<Checksums>,
    from: IncludedFrom,
}

async fn used_pack(
    context: &ResolveContext<'_>,
    source: &AddonSource,
    written: Option<Checksums>,
) -> Result<NamedPack, ProviderError> {
    if let AddonSource::File(file) = source {
        return Ok(NamedPack {
            location: Location::Path(file.from.clone()),
            checksums: written,
            from: IncludedFrom::Use(Box::new(source.clone())),
        });
    }
    let wanted = modpack_of(context.app, source).await?;

    let root = RelativePath::root();
    let context = ResolveContext {
        folder: &root,
        ..*context
    };
    let mut resolved = wanted.resolve(&context).await?;
    if let AddonSource::CurseForge(addon) = &mut resolved.resolved {
        addon.project = source.name();
    }
    let used = EntryNodeKind::Use.label(source);
    let downloads: Vec<&Download> = resolved
        .packages
        .iter()
        .flat_map(ResolvedPackage::downloads)
        .collect();
    let download = match downloads.as_slice() {
        [download] => *download,
        [] => return Err(ProviderError::NoPackFile { used }),
        _ => return Err(ProviderError::SeveralPackFiles { used }),
    };

    Ok(NamedPack {
        location: Location::from(download.url.clone()),
        checksums: Some(written.unwrap_or_else(|| download.checksums.clone())),
        from: IncludedFrom::Use(Box::new(resolved.resolved)),
    })
}

async fn modpack_of(ctx: &AppContext, source: &AddonSource) -> Result<AddonSource, ProviderError> {
    let (name, is_a_modpack, found) = match source {
        AddonSource::Modrinth(addon) => {
            let project = ctx
                .modrinth_projects
                .project(&ctx.modrinth(), &ModrinthProjectId(addon.id.clone()))
                .await?
                .ok_or_else(|| ProviderError::NotFound {
                    kind: "Modrinth project",
                    name: addon.id.clone(),
                })?;

            (
                &addon.id,
                project.project_type == Some(ModrinthProjectType::Modpack),
                source.clone(),
            )
        }
        AddonSource::CurseForge(addon) => {
            let client = ctx
                .curseforge()
                .ok_or_else(|| ProviderError::NoCurseForgeKey {
                    name: addon.project.clone(),
                })?;
            let section = CurseForgeClass::Modpacks;
            let project = find_project(&client, &addon.project, section).await?;
            let numbered = CurseForgeAddon {
                project: project.id.to_string(),
                ..addon.clone()
            };

            (
                &addon.project,
                project.class_id == Some(section),
                AddonSource::CurseForge(numbered),
            )
        }
        _ => return Ok(source.clone()),
    };

    if is_a_modpack {
        Ok(found)
    } else {
        Err(ProviderError::NotAModpack { name: name.clone() })
    }
}

async fn another_format(
    context: &ResolveContext<'_>,
    location: &Location,
    declared: PackFormat,
) -> Option<ProviderError> {
    let fetched = fetch_pack(context.app, context.manifest, location, None)
        .await
        .ok()?;
    let found = match ModpackKind::of_zip(Cursor::new(&fetched.bytes)) {
        Some(kind) => kind.format(),
        None if serde_json::from_slice::<PackweaveManifest>(&fetched.bytes).is_ok() => {
            PackFormat::Packweave
        }
        None => PackwizPackReader::parse(fetched.location, &fetched.bytes)
            .is_ok()
            .then_some(PackFormat::Packwiz)?,
    };

    (found != declared).then(|| ProviderError::AnotherPackFormat {
        found: found.pack_with_article(),
        declared: declared.pack_with_article(),
    })
}

async fn store_pack(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
) -> Result<(ObjectKey, Archive), ProviderError> {
    let location = context.manifest.join(&pack.location.to_string())?;
    let expected = pack.checksums.as_ref();
    let (sha512, stored) = context
        .this_run
        .copy_into_store(context.app, &location, expected)
        .await?;
    let checksums = match pack.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };
    let archive = Archive {
        location: pack.location.clone(),
        checksums,
    };

    Ok((stored.key, archive))
}

fn extracted(
    archive: &Archive,
    side: Side,
    files: impl Iterator<Item = (RelativePath, RelativePath)>,
) -> Option<ResolvedPackage> {
    let artifacts: Vec<PackageArtifact> = files
        .map(|(from, to)| PackageArtifact { from, to: Some(to) })
        .collect();

    (!artifacts.is_empty()).then(|| ResolvedPackage {
        inputs: vec![PinnedInput::Archive(archive.clone())],
        recipe: BuildRecipe {
            build: None,
            artifacts,
        },
        meta: PackageMeta {
            side,
            ..PackageMeta::default()
        },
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

pub async fn read_pack_details(
    ctx: &AppContext,
    manifest: &Location,
    kind: PackFormat,
    pack: &Location,
) -> Result<PackDetails, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, pack, None).await?;

    Ok(match kind {
        PackFormat::Packwiz => PackwizPackReader::parse(fetched.location, &fetched.bytes)?
            .pack()
            .into(),
        PackFormat::CurseForge => {
            (&CurseForgeReader::open(Cursor::new(fetched.bytes))?.manifest).into()
        }
        PackFormat::Packweave => PackweavePackReader::parse(fetched.location, &fetched.bytes)?
            .manifest()
            .into(),
        PackFormat::Mrpack => MrpackReader::open(Cursor::new(fetched.bytes))?.index.into(),
    })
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
