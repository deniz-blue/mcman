use kdl::KdlNode;
use mcman_kdl::{Errors, KdlMaybeRead, KdlNamedNode};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, modrinth::ModrinthAddon, Addon, AddonKind, AddonSource},
    manifest::Directory,
    platform::Platform,
};
use mcman_modpack::packwiz::{PackwizPack, INDEX_TOML, PACK_TOML};
use mcman_types::Side;
use toml_edit::{DocumentMut, Item};

use crate::{
    packwiz::{PackwizFolderPack, METAFILE_SUFFIX},
    Actions, Entry, EntryId, EntryKind, EntrySource, ModrinthRef, PackHeader, Setting,
};

pub fn header(pack: &PackwizFolderPack) -> PackHeader {
    let parsed = pack
        .text(PACK_TOML)
        .and_then(|text| toml::from_str::<PackwizPack>(text).ok());
    let Some(parsed) = parsed else {
        return PackHeader::default();
    };

    PackHeader {
        new_entries_are_pinned: false,
        targets: Vec::new(),
        name: parsed.name,
        minecraft: parsed.versions.get("minecraft").cloned(),
        platforms: parsed
            .versions
            .iter()
            .filter_map(|(platform, version)| platform_named(platform, version))
            .collect(),
        loaders: parsed
            .versions
            .keys()
            .filter(|key| *key != "minecraft")
            .flat_map(|key| match key.as_str() {
                "quilt" => vec!["quilt".to_owned(), "fabric".to_owned()],
                _ => vec![key.clone()],
            })
            .collect(),
    }
}

fn platform_named(name: &str, version: &str) -> Option<Platform> {
    let mut node = KdlNode::new("platform");
    node.push(name);
    let property = match name {
        "fabric" | "quilt" | "neoforge" | "forge" => "loader",
        _ => "version",
    };
    node.push((property, version));

    <Platform as KdlMaybeRead>::read(&node, &mut Errors::default())
}

pub fn entries(pack: &PackwizFolderPack) -> Vec<Entry> {
    let mut roots = Vec::new();

    for path in pack.files.keys() {
        if path == PACK_TOML || path == INDEX_TOML {
            continue;
        }
        place(&mut roots, pack, path, 0);
    }
    sort(&mut roots);

    roots
}

fn place(entries: &mut Vec<Entry>, pack: &PackwizFolderPack, path: &str, from: usize) {
    let Some(slash) = path[from..].find('/').map(|slash| from + slash) else {
        entries.push(file(pack, path, &path[from..]));
        return;
    };
    let id = EntryId(path[..=slash].to_owned());
    let index = match entries.iter().position(|entry| entry.id == id) {
        Some(index) => index,
        None => {
            let mut folder = Entry::new(id, EntryKind::Directory, &path[from..slash]);
            folder.folder = path[..from.saturating_sub(1)].to_owned();
            folder.node = Directory::NODE_NAME;
            folder.takes = vec![Addon::NODE_NAME];
            entries.push(folder);
            entries.len() - 1
        }
    };

    place(&mut entries[index].children, pack, path, slash + 1);
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| {
        (
            entry.kind != EntryKind::Directory,
            entry.name.to_lowercase(),
        )
    });

    for entry in entries {
        sort(&mut entry.children);
    }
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
    entry.side = Setting {
        own: string(metafile.get("side")).and_then(|side| side.parse().ok()),
        inherited: None,
    };
    entry.modrinth = modrinth.and_then(|modrinth| {
        Some(ModrinthRef {
            project: string(modrinth.get("mod-id"))?,
            version_id: string(modrinth.get("version")),
            sha512: hash
                .clone()
                .filter(|_| hash_format.as_deref() == Some("sha512")),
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
        return Some(AddonSource::Modrinth(ModrinthAddon {
            id: modrinth.project.clone(),
            version: modrinth.version_id.clone(),
            loader: None,
            files: Vec::new(),
        }));
    }
    let curseforge = update?.get("curseforge")?;
    let number = |key| curseforge.get(key).and_then(Item::as_integer);

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: number("project-id")?.to_string(),
        version: number("file-id").map(|file| file.to_string()),
    }))
}

pub fn projects_present(pack: &PackwizFolderPack, side: Side) -> Vec<String> {
    let mut present = Vec::new();
    collect(&entries(pack), side, &mut present);

    present
}

fn collect(entries: &[Entry], side: Side, present: &mut Vec<String>) {
    for entry in entries {
        let own = entry.side.own.unwrap_or_default();

        if let Some(modrinth) = &entry.modrinth {
            if own == Side::Both || own == side {
                present.push(modrinth.project.clone());
            }
        }
        collect(&entry.children, side, present);
    }
}
