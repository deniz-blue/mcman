use std::io::Cursor;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, file::FileAddon, AddonMeta, AddonSource},
    lockfile::{Entry, File},
    manifest::{Include, IncludedFrom, PackFormat},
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
    addon::ResolveContext, context::AppContext, error::ProviderError,
    include::details::PackDetails, locking::LockKey,
};
use mcman_modpack::kind::ModpackKind;

mod curseforge;
pub mod curseforge_zip;
pub mod details;
pub(crate) mod exclude;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;
mod used;

/// The whole pack, both sides and everything excluded still in it, with what each exclude
/// names looked up beside the pack file.
pub async fn resolve_include(
    context: &ResolveContext<'_>,
    include: &Include,
    held: Option<&Entry>,
) -> Result<Entry, ProviderError> {
    let unchanged = match held {
        Some(held) => !has_changed(context, include, held).await?,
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

    for exclude in &include.pack().excludes {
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

struct NamedPack {
    location: Location,
    checksums: Option<Checksums>,
    key: String,
    addon: Option<AddonSource>,
}

impl NamedPack {
    fn at(location: Location, checksums: Option<Checksums>) -> Result<Self, ProviderError> {
        let path = pack_file_name(&location)?;
        let written = match &location {
            Location::Url(url) => AddonSource::Download(DownloadAddon {
                url: url.to_string(),
                path,
                checksums: None,
                size: None,
            }),
            Location::Path(from) => AddonSource::File(FileAddon {
                from: from.clone(),
                path,
                url: None,
            }),
        };

        Ok(Self {
            location,
            checksums,
            key: written.line(),
            addon: None,
        })
    }
}

async fn read_include(
    context: &ResolveContext<'_>,
    include: &Include,
) -> Result<Entry, ProviderError> {
    let pack = include.pack();
    let kind = include.kind();
    let named = match &pack.from {
        IncludedFrom::Location(location) => {
            NamedPack::at(location.clone(), pack.checksums.clone())?
        }
        IncludedFrom::Use(source) => {
            NamedPack::used(context, source, pack.checksums.clone()).await?
        }
    };
    let read = match kind {
        PackFormat::Mrpack => mrpack::read(context, &named).await,
        PackFormat::CurseForge => curseforge_zip::read(context, &named).await,
        PackFormat::Packwiz => packwiz::read(context, &named).await,
        PackFormat::Packweave => packweave::read(context, &named).await,
    };
    let read = match read {
        Ok(read) => read,
        Err(error) => {
            let other = another_format(context, &named.location, kind).await;
            return Err(other.unwrap_or(error));
        }
    };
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

/// A pack given as a local path is read again once the file differs from what was locked.
async fn has_changed(
    context: &ResolveContext<'_>,
    include: &Include,
    held: &Entry,
) -> Result<bool, ProviderError> {
    let Some(location @ Location::Path(_)) = include.pack().location() else {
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

fn pack_file_name(location: &Location) -> Result<RelativePath, ProviderError> {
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

/// Where `file` is for the pack file at `pack`.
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
