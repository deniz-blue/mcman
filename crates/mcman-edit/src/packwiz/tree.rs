use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, modrinth::ModrinthAddon, AddonKind, AddonSource,
};
use mcman_modpack::packwiz::{PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{DocumentMut, Item as TomlItem};

use crate::{
    directories::in_directories,
    packwiz::{PackwizFolderPack, METAFILE_SUFFIX},
    AddonItem, Entry, EntryId, Item, Listing, PackHeader,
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

fn metafile_at(pack: &PackwizFolderPack, path: &str) -> Option<DocumentMut> {
    let text = path
        .ends_with(METAFILE_SUFFIX)
        .then(|| pack.text(path))
        .flatten()?;

    text.parse().ok()
}

fn file(pack: &PackwizFolderPack, path: &str, name: &str) -> Entry {
    let id = EntryId(path.to_owned());
    let described = metafile_at(pack, path).map(|metafile| described(id.clone(), name, &metafile));
    let mut entry = described.unwrap_or_else(|| {
        let item = Item::File {
            version: None,
            is_disabled: false,
        };

        Entry::new(id, name, item)
    });
    entry.folder = path[..path.len() - name.len()]
        .trim_end_matches('/')
        .to_owned();

    entry
}

pub fn details(pack: &PackwizFolderPack, id: &EntryId) -> Vec<(&'static str, String)> {
    metafile_at(pack, &id.0)
        .map(|metafile| file_details(&metafile))
        .unwrap_or_default()
}

fn string(item: Option<&TomlItem>) -> Option<String> {
    item.and_then(TomlItem::as_str).map(str::to_owned)
}

fn downloaded(metafile: &DocumentMut, key: &str) -> Option<String> {
    string(
        metafile
            .get("download")
            .and_then(|download| download.get(key)),
    )
}

fn file_details(metafile: &DocumentMut) -> Vec<(&'static str, String)> {
    let project = metafile
        .get("update")
        .and_then(|update| update.get("curseforge"))
        .and_then(|curseforge| curseforge.get("project-id"))
        .and_then(TomlItem::as_integer);
    let hash_format = downloaded(metafile, "hash-format").unwrap_or_default();
    let details = [
        ("curseforge", project.map(|id| id.to_string())),
        ("file", string(metafile.get("filename"))),
        ("url", downloaded(metafile, "url")),
        (
            "hash",
            downloaded(metafile, "hash").map(|hash| format!("{hash_format} {hash}")),
        ),
    ];

    details
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?)))
        .collect()
}

fn described(id: EntryId, file_name: &str, metafile: &DocumentMut) -> Entry {
    let update = metafile.get("update");
    let unnamed = if update.and_then(|update| update.get("curseforge")).is_some() {
        AddonKind::CurseForge
    } else {
        AddonKind::Download
    };
    let listing = updated_from(update).map_or(Listing::Unnamed(unnamed), Listing::Addon);
    let is_pinned = metafile.get("pin").and_then(TomlItem::as_bool) == Some(true);
    let hash_format = downloaded(metafile, "hash-format");
    let is_sha512 = hash_format.as_deref() == Some(ChecksumAlgorithm::Sha512.name());
    let item = Item::Addon(AddonItem {
        sha512: downloaded(metafile, "hash").filter(|_| is_sha512),
        is_pinned,
        ..AddonItem::of(listing)
    });

    let name = string(metafile.get("name")).unwrap_or_else(|| file_name.to_owned());
    let mut entry = Entry::new(id, name, item);
    entry.meta.side = string(metafile.get("side")).and_then(|side| side.parse().ok());

    entry
}

fn updated_from(update: Option<&TomlItem>) -> Option<AddonSource> {
    let update = update?;
    let modrinth = update.get("modrinth").and_then(|modrinth| {
        let project = string(modrinth.get("mod-id"))?;

        Some(ModrinthAddon::new(project, string(modrinth.get("version"))))
    });
    if let Some(modrinth) = modrinth {
        return Some(AddonSource::Modrinth(modrinth));
    }
    let curseforge = update.get("curseforge")?;
    let number = |key| curseforge.get(key).and_then(TomlItem::as_integer);

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: number("project-id")?.to_string(),
        version: number("file-id").map(|file| file.to_string()),
        channel: None,
    }))
}
