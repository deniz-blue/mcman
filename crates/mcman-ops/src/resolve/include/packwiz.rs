use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::OptionalInstall,
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::{
            curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin, PinnedInput,
        },
        ResolvedPackage,
    },
};
use mcman_modpack::packwiz::{
    metafile_name, PackwizEntry, PackwizError, PackwizListedMetafile, PackwizMetafile,
    PackwizOption, PackwizPackReader, UNSUP_TOML, UNSUP_VERSION,
};
use mcman_output::{Outcome, TaskHandle};
use mcman_types::Side;

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{
        addon::ResolveContext,
        concurrency::join_at_most,
        error::ProviderError,
        include::{
            curseforge::{downloads_from_curseforge, CurseForgeEntry},
            fetch_pack, folder_of, IncludedDownload, NamedPack, ReadPack,
        },
    },
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
    side: Side,
) -> Result<ReadPack, ProviderError> {
    let ResolveContext {
        app: ctx,
        manifest,
        parent,
        ..
    } = *context;
    let named = &pack.location;
    let expected = pack.checksums.as_ref();
    let fetched = fetch_pack(ctx, manifest, named, expected).await?;
    let pack_location = fetched.location.clone();
    let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
    let is_for_unsup = reader.pack().versions.contains_key(UNSUP_VERSION);
    let index = reader.fetch_index(&ctx.cached_http).await?;

    let tasks = index
        .entries()
        .map(|entry| resolve_entry(ctx, entry, side, parent));
    let files: Vec<Option<IncludedFile>> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;

    let mut packages: Vec<ResolvedPackage> = Vec::new();
    let mut beside_pack = PinnedFolder {
        location: folder_of(&named.to_string()),
        files: Vec::new(),
    };

    let mut on_curseforge = Vec::new();

    for file in files.into_iter().flatten() {
        match file {
            IncludedFile::Download(package) => packages.push(package),
            IncludedFile::OnCurseForge(entry) => on_curseforge.push(entry),
            IncludedFile::BesidePack(file) => beside_pack.files.push(file),
        }
    }

    packages.extend(curseforge_packages(ctx, on_curseforge).await?);

    if is_for_unsup {
        let unsup = unsup_toml_beside(ctx, &pack_location).await?;
        beside_pack.files.retain(|file| {
            Some(&file.destination) != unsup.as_ref().map(|unsup| &unsup.destination)
        });
        beside_pack.files.extend(unsup);
    }

    if !beside_pack.files.is_empty() {
        packages.push(ResolvedPackage::of_inputs(vec![PinnedInput::Folder(
            beside_pack,
        )]));
    }

    Ok(ReadPack {
        checksums: expected.cloned(),
        packages,
    })
}

enum IncludedFile {
    Download(ResolvedPackage),
    OnCurseForge(CurseForgeEntry),
    BesidePack(PinnedFile),
}

async fn curseforge_packages(
    ctx: &AppContext,
    on_curseforge: Vec<CurseForgeEntry>,
) -> Result<Vec<ResolvedPackage>, ProviderError> {
    let listings: Vec<_> = on_curseforge
        .iter()
        .map(|entry| {
            (
                entry.metafile_path.clone(),
                entry.metafile.name.clone(),
                entry.metafile.option.clone(),
            )
        })
        .collect();
    let downloads = downloads_from_curseforge(ctx, on_curseforge).await?;

    Ok(downloads
        .into_iter()
        .zip(listings)
        .map(|(download, (metafile, name, option))| {
            listed_as(download.into(), &metafile, name, option)
        })
        .collect())
}

async fn unsup_toml_beside(
    ctx: &AppContext,
    pack: &Location,
) -> Result<Option<PinnedFile>, ProviderError> {
    let bytes = match pack.join(UNSUP_TOML)?.read_bytes(&ctx.cached_http).await {
        Ok(bytes) => bytes,
        Err(error) if error.is_not_found() => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let algorithm = ChecksumAlgorithm::Sha256;
    let path = RelativePath::parse(UNSUP_TOML)?;

    Ok(Some(PinnedFile {
        path_in_folder: path.as_path().to_owned(),
        destination: path,
        checksums: Checksums::new(algorithm, algorithm.digest(&bytes))?,
        executable: false,
        url: None,
    }))
}

async fn resolve_entry(
    ctx: &AppContext,
    entry: PackwizEntry<'_>,
    side: Side,
    parent: &TaskHandle,
) -> Result<Option<IncludedFile>, ProviderError> {
    let path = entry.path();

    if !entry.is_metafile() {
        return Ok(Some(IncludedFile::BesidePack(PinnedFile {
            path_in_folder: entry.path_from_pack().as_path().to_owned(),
            destination: path.clone(),
            checksums: entry.checksums()?,
            executable: false,
            url: None,
        })));
    }

    let task = parent.task(path.to_string());
    let metafile = entry.read_metafile(&ctx.cached_http).await?;
    task.finish(Outcome::Fetched, None);

    let included = match metafile {
        PackwizListedMetafile::ByUrl(metafile) if metafile.side.overlaps(side) => {
            let download = IncludedDownload {
                download: to_download(&metafile, path)?,
                side: metafile.side,
            };

            IncludedFile::Download(listed_as(
                download.into(),
                path,
                metafile.name,
                metafile.option,
            ))
        }
        PackwizListedMetafile::OnCurseForge(metafile) if metafile.side.overlaps(side) => {
            IncludedFile::OnCurseForge(CurseForgeEntry {
                metafile_path: path.clone(),
                metafile,
            })
        }
        _ => return Ok(None),
    };

    Ok(Some(included))
}

fn listed_as(
    mut package: ResolvedPackage,
    metafile: &RelativePath,
    name: String,
    option: Option<PackwizOption>,
) -> ResolvedPackage {
    package.meta.display_name = Some(name);
    package.meta.metafile = metafile_name(metafile).map(str::to_owned);
    package.meta.optional = option
        .filter(|option| option.optional)
        .map(|option| OptionalInstall {
            on_by_default: option.default,
            description: option.description,
        });

    package
}

fn to_download(metafile: &PackwizMetafile, path: &RelativePath) -> Result<Download, PackwizError> {
    let update = metafile.update.as_ref();
    let modrinth = update
        .and_then(|update| update.modrinth.as_ref())
        .map(|listed| ModrinthOrigin {
            project_id: listed.mod_id.clone(),
            project_slug: None,
            project_title: metafile.name.clone(),
            version_id: listed.version.clone(),
        });
    let curseforge = update
        .and_then(|update| update.curseforge.as_ref())
        .map(|listed| CurseForgeOrigin {
            project_id: listed.project_id,
            project_title: None,
            file_id: listed.file_id,
        });

    Ok(Download {
        url: metafile.download.url.clone(),
        path: metafile.file_path(path),
        checksums: metafile
            .checksums()
            .map_err(PackwizError::invalid_checksums(path))?,
        size: None,
        modrinth,
        curseforge,
    })
}
