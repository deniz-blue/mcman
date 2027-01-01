use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonSource,
        OptionalInstall,
    },
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::PinnedInput,
        ResolvedPackage,
    },
};
use mcman_modpack::packwiz::{
    metafile_name, PackwizEntry, PackwizError, PackwizListedMetafile, PackwizMetafile,
    PackwizMetafileUpdate, PackwizOption, PackwizPackReader, UNSUP_TOML, UNSUP_VERSION,
};
use mcman_output::{Outcome, TaskHandle};

use crate::{
    addon::ResolveContext,
    concurrency::join_at_most,
    context::{AppContext, CONCURRENCY},
    error::ProviderError,
    include::{
        curseforge::{downloads_from_curseforge, CurseForgeEntry},
        fetch_pack, folder_of, IncludedDownload, NamedPack, ReadPack,
    },
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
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
        .map(|entry| resolve_entry(ctx, entry, parent));
    let files: Vec<IncludedFile> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;

    let mut packages: Vec<ResolvedPackage> = Vec::new();
    let mut beside_pack = PinnedFolder {
        location: folder_of(&named.to_string()),
        files: Vec::new(),
    };

    let mut on_curseforge = Vec::new();

    for file in files {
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
    parent: &TaskHandle,
) -> Result<IncludedFile, ProviderError> {
    let path = entry.path();

    if !entry.is_metafile() {
        return Ok(IncludedFile::BesidePack(PinnedFile {
            path_in_folder: entry.path_from_pack().as_path().to_owned(),
            destination: path.clone(),
            checksums: entry.checksums()?,
            executable: false,
            url: None,
        }));
    }

    let task = parent.task(path.to_string());
    let metafile = entry.read_metafile(&ctx.cached_http).await?;
    task.finish(Outcome::Fetched, None);

    let included = match metafile {
        PackwizListedMetafile::ByUrl(metafile) => {
            let download = IncludedDownload {
                download: to_download(&metafile, path)?,
                side: metafile.side,
                source: metafile.update.as_ref().and_then(listed_source),
            };

            IncludedFile::Download(listed_as(
                download.into(),
                path,
                metafile.name,
                metafile.option,
            ))
        }
        PackwizListedMetafile::OnCurseForge(metafile) => {
            IncludedFile::OnCurseForge(CurseForgeEntry {
                metafile_path: path.clone(),
                metafile,
            })
        }
    };

    Ok(included)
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

fn listed_source(update: &PackwizMetafileUpdate) -> Option<AddonSource> {
    let curseforge = update.curseforge.as_ref().map(|listed| {
        AddonSource::CurseForge(CurseForgeAddon {
            project: listed.project_id.to_string(),
            version: Some(listed.file_id.to_string()),
            channel: None,
        })
    });

    curseforge.or_else(|| {
        let listed = update.modrinth.as_ref()?;
        let addon = ModrinthAddon::new(&listed.mod_id, Some(listed.version.clone()));

        Some(AddonSource::Modrinth(addon))
    })
}

fn to_download(
    metafile: &PackwizMetafile,
    path: &RelativePath,
) -> Result<DownloadAddon, PackwizError> {
    Ok(DownloadAddon {
        url: metafile.download.url.clone(),
        path: metafile.file_path(path),
        checksums: Some(
            metafile
                .checksums()
                .map_err(PackwizError::invalid_checksums(path))?,
        ),
        size: None,
    })
}
