use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, modrinth::ModrinthAddon, AddonKind, AddonSource,
};
use mcman_modpack::packwiz::{PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{DocumentMut, Item};

use crate::{
    directories::in_directories,
    packwiz::{PackwizFolderPack, METAFILE_SUFFIX},
    AddonRow, Entry, EntryId, FileRow, Listing, PackHeader, Row, Version,
};

pub fn header(pack: &PackwizFolderPack) -> PackHeader {
    let parsed = pack
        .text(PACK_TOML)
        .and_then(|text| toml::from_str::<PackwizPack>(text).ok());

    match parsed {
        Some(parsed) => PackHeader::of_versions(parsed.name, &parsed.versions),
        None => PackHeader::default(),
    }
}

pub fn entries(pack: &PackwizFolderPack) -> Vec<Entry> {
    let files = pack
        .files
        .current
        .keys()
        .filter(|path| *path != PACK_TOML && *path != INDEX_TOML)
        .map(|path| file(pack, path, path.rsplit('/').next().unwrap_or(path)))
        .collect();

    in_directories(files)
}

fn file(pack: &PackwizFolderPack, path: &str, name: &str) -> Entry {
    let metafile = path
        .ends_with(METAFILE_SUFFIX)
        .then(|| pack.text(path))
        .flatten()
        .and_then(|text| text.parse::<DocumentMut>().ok());
    let id = EntryId(path.to_owned());
    let mut entry = match metafile {
        Some(metafile) => described(id, name, &metafile),
        None => Entry::new(id, name, Row::File(FileRow::default())),
    };
    entry.folder = path[..path.len() - name.len()]
        .trim_end_matches('/')
        .to_owned();

    entry
}

fn string(item: Option<&Item>) -> Option<String> {
    item.and_then(Item::as_str).map(str::to_owned)
}

fn described(id: EntryId, file_name: &str, metafile: &DocumentMut) -> Entry {
    let download = metafile.get("download");
    let update = metafile.get("update");
    let hash_format = string(download.and_then(|d| d.get("hash-format")));
    let hash = string(download.and_then(|d| d.get("hash")));
    let curseforge = update.and_then(|update| update.get("curseforge"));
    let project = curseforge
        .and_then(|curseforge| curseforge.get("project-id"))
        .and_then(Item::as_integer);
    let unnamed = if curseforge.is_some() {
        AddonKind::CurseForge
    } else {
        AddonKind::Download
    };
    let listing = updated_from(update).map_or(Listing::Unnamed(unnamed), Listing::Addon);
    let is_pinned = metafile.get("pin").and_then(Item::as_bool) == Some(true);
    let sha512 = hash
        .clone()
        .filter(|_| hash_format.as_deref() == Some(ChecksumAlgorithm::Sha512.name()));
    let details = [
        ("curseforge", project.map(|id| id.to_string())),
        ("file", string(metafile.get("filename"))),
        ("url", string(download.and_then(|d| d.get("url")))),
        (
            "hash",
            hash.map(|hash| format!("{} {hash}", hash_format.unwrap_or_default())),
        ),
    ];
    let row = AddonRow {
        version: if is_pinned {
            Version::Pinned(None)
        } else {
            Version::Other(None)
        },
        sha512,
        details: details
            .into_iter()
            .filter_map(|(label, value)| Some((label, value?)))
            .collect(),
        ..AddonRow::of(listing)
    };

    let name = string(metafile.get("name")).unwrap_or_else(|| file_name.to_owned());
    let mut entry = Entry::new(id, name, Row::Addon(row));
    entry.side = string(metafile.get("side")).and_then(|side| side.parse().ok());

    entry
}

fn updated_from(update: Option<&Item>) -> Option<AddonSource> {
    let update = update?;
    let modrinth = update.get("modrinth").and_then(|modrinth| {
        let project = string(modrinth.get("mod-id"))?;

        Some(ModrinthAddon::new(project, string(modrinth.get("version"))))
    });
    if let Some(modrinth) = modrinth {
        return Some(AddonSource::Modrinth(modrinth));
    }
    let curseforge = update.get("curseforge")?;
    let number = |key| curseforge.get(key).and_then(Item::as_integer);

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: number("project-id")?.to_string(),
        version: number("file-id").map(|file| file.to_string()),
        channel: None,
    }))
}
