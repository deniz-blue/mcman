use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlNamedNode;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, modrinth::ModrinthAddon, Addon, AddonKind, AddonSource,
};
use mcman_modpack::packwiz::{PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{DocumentMut, Item};

use crate::{
    directories::in_directories,
    packwiz::{PackwizFolderPack, METAFILE_SUFFIX},
    Actions, Entry, EntryId, EntryKind, EntrySource, Inheritable, ModrinthRef, PackHeader,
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
    let mut entry = Entry::new(EntryId(path.to_owned()), EntryKind::File, name);
    entry.folder = path[..path.len() - name.len()]
        .trim_end_matches('/')
        .to_owned();
    entry.source = Some(EntrySource::Addon(AddonKind::File));
    entry.node = Addon::NODE_NAME;

    let metafile = path
        .ends_with(METAFILE_SUFFIX)
        .then(|| pack.text(path))
        .flatten()
        .and_then(|text| text.parse::<DocumentMut>().ok());
    if let Some(metafile) = metafile {
        describe(&mut entry, &metafile);
    }

    entry
}

fn string(item: Option<&Item>) -> Option<String> {
    item.and_then(Item::as_str).map(str::to_owned)
}

fn describe(entry: &mut Entry, metafile: &DocumentMut) {
    let download = metafile.get("download");
    let update = metafile.get("update");
    let modrinth = update.and_then(|update| update.get("modrinth"));
    let pinned = metafile.get("pin").and_then(Item::as_bool) == Some(true);
    let hash_format = string(download.and_then(|d| d.get("hash-format")));
    let hash = string(download.and_then(|d| d.get("hash")));

    entry.kind = EntryKind::Addon;
    entry.name = string(metafile.get("name")).unwrap_or_else(|| entry.name.clone());
    entry.pinned = pinned;
    entry.side = Inheritable {
        own: string(metafile.get("side")).and_then(|side| side.parse().ok()),
        inherited: None,
    };
    entry.modrinth = modrinth.and_then(|modrinth| {
        Some(ModrinthRef {
            project: string(modrinth.get("mod-id"))?,
            version_id: string(modrinth.get("version")),
            sha512: hash
                .clone()
                .filter(|_| hash_format.as_deref() == Some(ChecksumAlgorithm::Sha512.name())),
            loader: None,
        })
    });
    let kind = match (&entry.modrinth, update.and_then(|u| u.get("curseforge"))) {
        (Some(_), _) => AddonKind::Modrinth,
        (None, Some(_)) => AddonKind::CurseForge,
        (None, None) => AddonKind::Download,
    };
    entry.source = Some(EntrySource::Addon(kind));
    entry.addon = updated_from(entry.modrinth.as_ref(), update);
    entry.version_field = entry.modrinth.is_some().then_some("version");
    let curseforge = update
        .and_then(|update| update.get("curseforge"))
        .and_then(|curseforge| curseforge.get("project-id"))
        .and_then(Item::as_integer);
    let listed = [
        ("curseforge", curseforge.map(|id| id.to_string())),
        ("file", string(metafile.get("filename"))),
        ("url", string(download.and_then(|d| d.get("url")))),
        (
            "hash",
            hash.map(|hash| format!("{} {hash}", hash_format.unwrap_or_default())),
        ),
    ];
    entry.details = listed
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?)))
        .collect();
    entry.actions = Actions {
        remove: true,
        relocate: true,
        set_side: true,
        update: entry.modrinth.is_some() && !pinned,
        pin: false,
    };
}

fn updated_from(modrinth: Option<&ModrinthRef>, update: Option<&Item>) -> Option<AddonSource> {
    if let Some(modrinth) = modrinth {
        return Some(AddonSource::Modrinth(ModrinthAddon::new(
            &modrinth.project,
            modrinth.version_id.clone(),
        )));
    }
    let curseforge = update?.get("curseforge")?;
    let number = |key| curseforge.get(key).and_then(Item::as_integer);

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: number("project-id")?.to_string(),
        version: number("file-id").map(|file| file.to_string()),
        channel: None,
    }))
}
