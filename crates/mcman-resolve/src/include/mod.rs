use std::io::Cursor;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    http::DownloadError,
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, AddonMeta},
    lockfile::{Entry, File},
    manifest::{Include, PackFormat},
};
use mcman_modpack::{
    curseforge::CurseForgeReader, mrpack::MrpackReader, packweave::PackweavePackReader,
    packwiz::PackwizPackReader,
};
use mcman_store::ObjectKey;
use mcman_types::Side;

use crate::{
    addon::ResolveContext,
    context::AppContext,
    error::ProviderError,
    include::{details::PackDetails, format::format_of, named::NamedPack, on_disk::pack_on_disk},
    locking::LockKey,
    package_cache::download::StoreDownloadError,
};

mod curseforge;
pub mod curseforge_zip;
pub mod details;
pub(crate) mod exclude;
mod format;
pub mod mrpack;
pub(crate) mod named;
pub(crate) mod on_disk;
pub mod packweave;
pub mod packwiz;

pub async fn resolve_include(
    context: &ResolveContext<'_>,
    include: &Include,
    held: Option<&Entry>,
) -> Result<Entry, ProviderError> {
    let unchanged = match held {
        Some(held) => !local_pack_has_changed(context, include, held).await?,
        None => false,
    };
    let mut entry = match held.filter(|_| unchanged) {
        Some(held) => {
            let mut held = held.clone();
            held.input.retain(|_, input| !input.output.is_empty());
            held
        }
        None => read_include(context, include).await?,
    };

    for exclude in &include.excludes {
        if !exclude.needs_lookup() {
            continue;
        }
        let key = exclude.lock_key(&[]);
        let found = match held.and_then(|held| held.input.get(&key)) {
            Some(found) => found.clone(),
            None => exclude::look_up(context.app, exclude, &entry.output).await?,
        };
        entry.input.insert(key, found);
    }

    Ok(entry)
}

struct ReadPack {
    pack: Vec<File>,
    files: Vec<File>,
}

async fn read_include(
    context: &ResolveContext<'_>,
    include: &Include,
) -> Result<Entry, ProviderError> {
    let named = NamedPack::of(context, include).await?;
    let (key, _) = store_pack(context, &named).await?;
    let contents = context.app.store.objects().open(&key)?;
    let read = match format_of(&include.label(), &named.location, contents)? {
        PackFormat::Mrpack => mrpack::read(context, &named).await,
        PackFormat::CurseForge => curseforge_zip::read(context, &named).await,
        PackFormat::Packwiz => packwiz::read(context, &named).await,
        PackFormat::Packweave => packweave::read(context, &named).await,
    }?;
    let pack_input = Entry {
        addon: named.addon,
        output: read.pack,
        ..Entry::default()
    };

    Ok(Entry {
        input: [(named.key, pack_input)].into(),
        output: read.files,
        ..Entry::default()
    })
}

async fn local_pack_has_changed(
    context: &ResolveContext<'_>,
    include: &Include,
    held: &Entry,
) -> Result<bool, ProviderError> {
    if include.source.is_pinned_by_lockfile() {
        return Ok(false);
    }
    let found = pack_on_disk(context.app, context.manifest, include, &include.source).await?;
    let Some(location) = found else {
        return Ok(false);
    };
    let pack = held.input.values().flat_map(|input| &input.output);

    for (index, file) in pack.enumerate() {
        let written = location.to_string();
        let named = match index {
            0 => written,
            _ => beside_pack(&written, file.source()),
        };
        let found = context.manifest.join(&named)?;
        let (checksums, _) = context
            .this_run
            .copy_into_store(context.app, &found, None)
            .await?;
        let locked = file.checksums.as_ref();
        let algorithm = ChecksumAlgorithm::Sha512;

        if locked.and_then(|locked| locked.get(algorithm)) != checksums.get(algorithm) {
            return Ok(true);
        }
    }

    Ok(false)
}

pub fn pack_file_name(location: &Location) -> Result<RelativePath, ProviderError> {
    let name = match location {
        Location::Url(url) => DownloadAddon::file_name_of(url.as_str()),
        Location::Path(path) => path
            .file_name()
            .and_then(|name| RelativePath::parse(&name.to_string_lossy()).ok()),
    };

    Ok(match name {
        Some(name) => name,
        None => RelativePath::parse("pack")?,
    })
}

fn pack_file(location: &Location, checksums: Checksums) -> Result<File, ProviderError> {
    let url = match location {
        Location::Url(url) => Some(url.to_string()),
        Location::Path(_) => None,
    };

    Ok(File {
        url,
        checksums: Some(checksums),
        ..File::at(pack_file_name(location)?)
    })
}

async fn store_pack(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
) -> Result<(ObjectKey, File), ProviderError> {
    let location = context.manifest.join(&pack.location.to_string())?;
    let expected = pack.checksums.as_ref();
    let (sha512, stored) = context
        .this_run
        .copy_into_store(context.app, &location, expected)
        .await?;
    if let Some(expected) = pack.size.filter(|size| *size != stored.size) {
        return Err(StoreDownloadError::from(DownloadError::Size {
            url: location.to_string(),
            expected,
            received: stored.size,
        })
        .into());
    }
    let checksums = match pack.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };

    Ok((stored.key, pack_file(&pack.location, checksums)?))
}

fn from_pack(
    side: Side,
    entries: impl Iterator<Item = (RelativePath, RelativePath)>,
) -> impl Iterator<Item = File> {
    entries.map(move |(from, path)| File {
        meta: on_side(side),
        ..File::copied(from, path)
    })
}

fn on_side(side: Side) -> Option<AddonMeta> {
    AddonMeta {
        side: side.narrowed(),
        ..AddonMeta::default()
    }
    .unless_default()
}

pub async fn pack_format(
    ctx: &AppContext,
    manifest: &Location,
    pack: &Location,
) -> Result<PackFormat, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, pack, None).await?;

    format_of(
        &pack.to_string(),
        &fetched.location,
        Cursor::new(fetched.bytes),
    )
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

pub(crate) fn beside_pack(pack: &str, file: &RelativePath) -> String {
    match pack.rsplit_once('/') {
        Some((folder, _)) if !folder.is_empty() => {
            format!("{}/{file}", folder.trim_end_matches('/'))
        }
        _ => file.to_string(),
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
