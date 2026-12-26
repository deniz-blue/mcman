use std::{collections::BTreeMap, io::Cursor};

use mcman_api::{
    curseforge::{CurseForgeClient, MODPACKS_CLASS},
    modrinth::ModrinthProjectId,
};
use mcman_io::{checksum::Checksums, location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{AddonSource, PackageMeta},
    manifest::{EntryKind, Include, IncludeKind, IncludedFrom, IncludedPack},
    package::{
        archive::Archive,
        artifact::PackageArtifact,
        recipe::BuildRecipe,
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
    platform::Platform,
    satisfies::LATEST,
};
use mcman_modpack::{
    curseforge::{CurseForgePackError, CurseForgeReader},
    mrpack::{MrpackError, MrpackReader},
    packweave::{pack::NO_LOADER, PackweaveManifest, PackweavePackReader},
    packwiz::PackwizPackReader,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    editing::ModpackKind,
    resolve::{
        addon::{curseforge::find_project, resolve_addon},
        FetchedThisRun, ProviderError, Resolved,
    },
};

mod curseforge;
pub mod curseforge_zip;
mod exclude;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;

pub async fn resolve_include(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    platforms: &[Platform],
    side: Side,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<Include>, ProviderError> {
    let pack = include.pack();
    let kind = include.kind();
    let named = match &pack.from {
        IncludedFrom::Location(location) => NamedPack {
            location: location.clone(),
            checksums: pack.checksums.clone(),
            from: pack.from.clone(),
        },
        IncludedFrom::Use(source) => {
            let written = pack.checksums.clone();
            used_pack(ctx, manifest, source, written, platforms, this_run, parent).await?
        }
    };
    let read_side = match pack.excludes.is_empty() {
        true => side,
        false => Side::Both,
    };
    let location = &named.location;
    let expected = named.checksums.as_ref();
    let read = match kind {
        IncludeKind::Mrpack => {
            mrpack::read(ctx, manifest, location, expected, read_side, this_run).await
        }
        IncludeKind::CurseForge => {
            curseforge_zip::read(ctx, manifest, location, expected, this_run).await
        }
        IncludeKind::Packwiz => {
            packwiz::read(ctx, manifest, location, expected, read_side, parent).await
        }
        IncludeKind::Packweave => {
            packweave::read(
                ctx, manifest, location, expected, read_side, this_run, parent,
            )
            .await
        }
    };
    let mut read = match read {
        Ok(read) => read,
        Err(error) => {
            let other = another_format(ctx, manifest, location, kind).await;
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
    ctx: &AppContext,
    manifest: &Location,
    source: &AddonSource,
    written: Option<Checksums>,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<NamedPack, ProviderError> {
    if let AddonSource::File(file) = source {
        return Ok(NamedPack {
            location: Location::Path(file.from.clone()),
            checksums: written,
            from: IncludedFrom::Use(Box::new(source.clone())),
        });
    }
    check_is_a_modpack(ctx, source).await?;

    let root = RelativePath::root();
    let resolved = resolve_addon(ctx, manifest, source, platforms, &root, this_run, parent).await?;
    let used = EntryKind::Use.label(source);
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

async fn check_is_a_modpack(ctx: &AppContext, source: &AddonSource) -> Result<(), ProviderError> {
    let (name, is_a_modpack) = match source {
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
                project.project_type.as_deref() == Some("modpack"),
            )
        }
        AddonSource::CurseForge(addon) => {
            let api_key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
                ProviderError::NoCurseForgeKey {
                    name: addon.project.clone(),
                }
            })?;
            let client = CurseForgeClient::with_base_url(
                ctx.http.clone(),
                &ctx.api_urls.curseforge,
                api_key,
            );
            let project = find_project(&client, &addon.project).await?;

            (&addon.project, project.class_id == Some(MODPACKS_CLASS))
        }
        _ => return Ok(()),
    };

    match is_a_modpack {
        true => Ok(()),
        false => Err(ProviderError::NotAModpack { name: name.clone() }),
    }
}

async fn another_format(
    ctx: &AppContext,
    manifest: &Location,
    location: &Location,
    declared: IncludeKind,
) -> Option<ProviderError> {
    let fetched = fetch_pack(ctx, manifest, location, None).await.ok()?;
    let found = match ModpackKind::of_zip(Cursor::new(&fetched.bytes)) {
        Some(ModpackKind::Mrpack) => IncludeKind::Mrpack,
        Some(ModpackKind::CurseForge) => IncludeKind::CurseForge,
        Some(ModpackKind::Packweave) => IncludeKind::Packweave,
        None if serde_json::from_slice::<PackweaveManifest>(&fetched.bytes).is_ok() => {
            IncludeKind::Packweave
        }
        None => PackwizPackReader::parse(fetched.location, &fetched.bytes)
            .is_ok()
            .then_some(IncludeKind::Packwiz)?,
    };

    (found != declared).then(|| ProviderError::AnotherPackFormat {
        found: a_pack_of(found),
        declared: a_pack_of(declared),
    })
}

fn a_pack_of(kind: IncludeKind) -> &'static str {
    match kind {
        IncludeKind::Mrpack => "an mrpack",
        IncludeKind::CurseForge => "a CurseForge pack",
        IncludeKind::Packwiz => "a packwiz pack",
        IncludeKind::Packweave => "a packweave pack",
    }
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackHeader {
    pub name: String,
    pub author: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub loader_versions: BTreeMap<String, String>,
}

pub async fn read_pack_header(
    ctx: &AppContext,
    manifest: &Location,
    kind: IncludeKind,
    pack: &Location,
) -> Result<PackHeader, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, pack, None).await?;

    Ok(match kind {
        IncludeKind::Packwiz => {
            let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
            let pack = reader.pack();

            PackHeader {
                name: pack.name.clone(),
                author: pack.author.clone(),
                version: pack.version.clone(),
                description: pack.description.clone(),
                loader_versions: pack.versions.clone(),
            }
        }
        IncludeKind::CurseForge => {
            let archive =
                ZipArchive::new(Cursor::new(fetched.bytes)).map_err(CurseForgePackError::Zip)?;
            let reader = CurseForgeReader::open(archive)?;
            let version = reader.manifest.version.clone();

            PackHeader {
                name: reader.manifest.name.clone(),
                author: Some(reader.manifest.author.clone()).filter(|author| !author.is_empty()),
                version: Some(version).filter(|version| !version.is_empty()),
                description: None,
                loader_versions: reader.loader_versions(),
            }
        }
        IncludeKind::Packweave => {
            let reader = PackweavePackReader::parse(fetched.location, &fetched.bytes)?;

            packweave_header(reader.manifest())
        }
        IncludeKind::Mrpack => {
            let archive = ZipArchive::new(Cursor::new(fetched.bytes)).map_err(MrpackError::Zip)?;
            let index = MrpackReader::open(archive)?.index;

            PackHeader {
                name: index.name,
                author: None,
                version: Some(index.version_id),
                description: index.summary,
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
        author: None,
        version: Some(pack.version.clone()),
        description: None,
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
