use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, modrinth::ModrinthAddon, AddonMeta, AddonSource,
        OptionalInstall,
    },
    lockfile::File,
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
        check_file_beside_pack,
        curseforge::{files_from_curseforge, CurseForgeEntry},
        fetch_pack, on_side, pack_file, pack_file_name, NamedPack, ReadPack,
    },
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
    included_from: &AddonSource,
) -> Result<ReadPack, ProviderError> {
    let ResolveContext {
        app: ctx,
        manifest,
        parent,
        ..
    } = *context;
    let expected = pack.checksums.as_ref();
    let fetched = fetch_pack(ctx, manifest, &pack.location, expected).await?;
    let pack_location = fetched.location.clone();
    let sha512 = checksum_of(ChecksumAlgorithm::Sha512, &fetched.bytes)?;
    let checksums = match pack.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };
    let pack_name = pack_file_name(&pack_location)?;
    check_file_beside_pack(included_from, &pack_location, &pack_name)?;
    let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
    let is_for_unsup = reader.pack().versions.contains_key(UNSUP_VERSION);
    check_file_beside_pack(included_from, &pack_location, &reader.pack().index.file)?;
    let index = reader.fetch_index(&ctx.cached_http).await?;
    for entry in index.entries().filter(|entry| entry.is_metafile()) {
        check_file_beside_pack(included_from, &pack_location, &entry.path_from_pack())?;
    }

    let tasks = index
        .entries()
        .map(|entry| resolve_entry(ctx, entry, parent));
    let listed: Vec<IncludedFile> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;

    let mut files = Vec::new();
    let mut beside_pack = Vec::new();
    let mut on_curseforge = Vec::new();

    for file in listed {
        match file {
            IncludedFile::Download(file) => files.push(file),
            IncludedFile::OnCurseForge(entry) => on_curseforge.push(entry),
            IncludedFile::BesidePack(file) => beside_pack.push(file),
        }
    }

    files.extend(curseforge_files(ctx, on_curseforge).await?);

    if is_for_unsup {
        if let Some(unsup) = unsup_toml_beside(ctx, included_from, &pack_location).await? {
            beside_pack.retain(|file| file.path != unsup.path);
            beside_pack.push(unsup);
        }
    }

    files.extend(beside_pack);

    Ok(ReadPack {
        pack: vec![pack_file(&pack.location, checksums)?],
        files,
    })
}

enum IncludedFile {
    Download(File),
    OnCurseForge(CurseForgeEntry),
    BesidePack(File),
}

fn checksum_of(algorithm: ChecksumAlgorithm, bytes: &[u8]) -> Result<Checksums, ProviderError> {
    Ok(Checksums::new(algorithm, algorithm.digest(bytes))?)
}

async fn curseforge_files(
    ctx: &AppContext,
    on_curseforge: Vec<CurseForgeEntry>,
) -> Result<Vec<File>, ProviderError> {
    let files = files_from_curseforge(ctx, &on_curseforge).await?;

    Ok(files
        .into_iter()
        .zip(on_curseforge)
        .map(|(file, entry)| {
            let metafile = entry.metafile;

            listed_as(file, &entry.metafile_path, metafile.name, metafile.option)
        })
        .collect())
}

async fn unsup_toml_beside(
    ctx: &AppContext,
    included_from: &AddonSource,
    pack: &Location,
) -> Result<Option<File>, ProviderError> {
    let location = check_file_beside_pack(included_from, pack, &RelativePath::parse(UNSUP_TOML)?)?;
    let bytes = match location.read_bytes(&ctx.cached_http).await {
        Ok(bytes) => bytes,
        Err(error) if error.is_not_found() => return Ok(None),
        Err(error) => return Err(error.into()),
    };

    Ok(Some(File {
        checksums: Some(checksum_of(ChecksumAlgorithm::Sha256, &bytes)?),
        ..File::at(RelativePath::parse(UNSUP_TOML)?)
    }))
}

async fn resolve_entry(
    ctx: &AppContext,
    entry: PackwizEntry<'_>,
    parent: &TaskHandle,
) -> Result<IncludedFile, ProviderError> {
    let path = entry.path();

    if !entry.is_metafile() {
        return Ok(IncludedFile::BesidePack(File {
            checksums: Some(entry.checksums()?),
            ..File::copied(entry.path_from_pack(), path.clone())
        }));
    }

    let task = parent.task(path.to_string());
    let metafile = entry.read_metafile(&ctx.cached_http).await?;
    task.finish(Outcome::Fetched, None);

    let included = match metafile {
        PackwizListedMetafile::ByUrl(metafile) => {
            let file = File {
                addon: metafile.update.as_ref().and_then(listed_source),
                meta: on_side(metafile.side),
                ..to_file(&metafile, path)?
            };

            IncludedFile::Download(listed_as(file, path, metafile.name, metafile.option))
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
    file: File,
    metafile: &RelativePath,
    name: String,
    option: Option<PackwizOption>,
) -> File {
    let optional = option
        .filter(|option| option.optional)
        .map(|option| OptionalInstall {
            default: option.default,
            description: option.description,
        });
    let meta = AddonMeta {
        name: Some(name),
        metafile: metafile_name(metafile).map(str::to_owned),
        optional,
        ..file.meta.clone().unwrap_or_default()
    };

    File {
        meta: Some(meta),
        ..file
    }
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

fn to_file(metafile: &PackwizMetafile, path: &RelativePath) -> Result<File, PackwizError> {
    Ok(File {
        url: Some(metafile.download.url.clone()),
        checksums: Some(
            metafile
                .checksums()
                .map_err(PackwizError::invalid_checksums(path))?,
        ),
        ..File::at(metafile.file_path(path))
    })
}
