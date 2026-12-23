use std::collections::BTreeMap;

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{Errors, KdlMaybeRead};
use mcman_model::{platform::Platform, satisfies::LATEST};

use crate::{
    kdl::{
        apply::{exact_pin, looks_like_version_id},
        nodes,
    },
    Actions, Entry, EntryKind, ModrinthRef, PackHeader, Setting, TargetName,
};

#[derive(Clone, Default)]
struct Inherited {
    side: Option<mcman_types::Side>,
    overwrite: Option<bool>,
    folder: String,
    in_package: bool,
}

pub fn header(text: &str, name: &str) -> PackHeader {
    let mut header = PackHeader {
        new_entries_are_pinned: true,
        name: name.to_owned(),
        ..PackHeader::default()
    };

    if let Ok(document) = nodes::document(text) {
        collect_header(document.nodes(), &mut header);
    }

    header
}

fn collect_header(list: &[KdlNode], header: &mut PackHeader) {
    for node in list {
        match node.name().value() {
            "platform" => add_platform(node, header),
            "meta" => {
                if let Some(name) = nodes::property(node, "name") {
                    header.name = name.to_owned();
                }
            }
            "group" => collect_header(children(node), header),
            "target" => header.targets.extend(target(node)),
            _ => {}
        }
    }
}

fn target(node: &KdlNode) -> Option<TargetName> {
    let name = nodes::argument(node, 0)?;

    Some(TargetName {
        name: name.to_owned(),
        kind: nodes::property(node, "type").unwrap_or(name).to_owned(),
    })
}

fn add_platform(node: &KdlNode, header: &mut PackHeader) {
    match nodes::argument(node, 0) {
        Some("minecraft") => {
            header.minecraft = header
                .minecraft
                .take()
                .or_else(|| nodes::property(node, "version").map(str::to_owned));
            header.platforms.extend(<Platform as KdlMaybeRead>::read(
                node,
                &mut Errors::default(),
            ));
        }
        Some(_) => {
            let platform = <Platform as KdlMaybeRead>::read(node, &mut Errors::default());
            for loader in platform.iter().flat_map(Platform::accepts) {
                if !header.loaders.iter().any(|known| known == loader) {
                    header.loaders.push((*loader).to_owned());
                }
            }
            header.platforms.extend(platform);
        }
        None => {}
    }
}

fn children(node: &KdlNode) -> &[KdlNode] {
    node.children().map(KdlDocument::nodes).unwrap_or_default()
}

pub fn entries(text: &str, updated: &BTreeMap<String, String>) -> Vec<Entry> {
    match nodes::document(text) {
        Ok(document) => list(document.nodes(), &[], &Inherited::default(), updated),
        Err(_) => Vec::new(),
    }
}

pub fn has_project(entries: &[Entry], name: &str) -> bool {
    entries.iter().any(|entry| {
        entry.name == name && entry.modrinth.is_some() || has_project(&entry.children, name)
    })
}

fn list(
    found: &[KdlNode],
    parent: &[usize],
    inherited: &Inherited,
    updated: &BTreeMap<String, String>,
) -> Vec<Entry> {
    found
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let indices: Vec<usize> = parent.iter().copied().chain([index]).collect();

            entry(node, &indices, inherited, updated)
        })
        .collect()
}

fn entry(
    node: &KdlNode,
    indices: &[usize],
    inherited: &Inherited,
    updated: &BTreeMap<String, String>,
) -> Option<Entry> {
    let id = nodes::id_of(indices);
    let first = nodes::argument(node, 0).unwrap_or_default();
    let mut entry = match node.name().value() {
        "dir" => Entry::new(id, EntryKind::Directory, first),
        "group" => Entry::new(id, EntryKind::Group, first),
        "package" => Entry::new(id, EntryKind::Package, first),
        "use" => addon(Entry::new(id, EntryKind::Addon, ""), node, updated),
        "include" => {
            let location = nodes::argument(node, 1).unwrap_or_default();
            let mut entry = Entry::new(id, EntryKind::Include, location);
            entry.source = format!("include {first}");
            entry
        }
        _ => return None,
    };

    dress(&mut entry, node, inherited);
    let inner = inside(&entry, inherited);
    entry.children = list(children(node), indices, &inner, updated);

    Some(entry)
}

fn dress(entry: &mut Entry, node: &KdlNode, inherited: &Inherited) {
    let is_group = entry.kind == EntryKind::Group;

    entry.side = Setting {
        own: nodes::property(node, "meta:side").and_then(|side| side.parse().ok()),
        inherited: inherited.side,
    };
    entry.overwrite = Setting {
        own: node.get("meta:overwrite").and_then(|value| value.as_bool()),
        inherited: inherited.overwrite,
    };
    entry.folder = inherited.folder.clone();
    entry.actions = Actions {
        remove: true,
        relocate: true,
        set_side: !is_group && entry.kind != EntryKind::Include && !inherited.in_package,
        update: entry.modrinth.is_some() && !inherited.in_package,
    };
}

fn inside(entry: &Entry, inherited: &Inherited) -> Inherited {
    let mut inner = inherited.clone();
    inner.side = entry.side.own.or(inherited.side);
    inner.overwrite = entry.overwrite.own.or(inherited.overwrite);
    inner.in_package |= entry.kind == EntryKind::Package;

    inner.folder = entry.inner_folder();

    inner
}

pub fn entry_name(source: &str, target: Option<&str>, artifact: Option<&str>) -> String {
    let Some(target) = target else {
        return source.to_owned();
    };

    match (source, artifact) {
        ("maven", Some(artifact)) => format!("{target}:{artifact}"),
        ("download", _) => target
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(source)
            .to_owned(),
        _ => target.to_owned(),
    }
}

fn follows_newest(source: &str, node: &KdlNode) -> bool {
    let pin = match source {
        "modrinth" | "curseforge" | "hangar" | "maven" | "spigot" => "version",
        "github" => "tag",
        "papermc" | "jenkins" => "build",
        "fabric" => "loader",
        _ => return false,
    };

    nodes::property(node, pin).is_none_or(|pin| [LATEST, "beta", "alpha"].contains(&pin))
}

fn addon(mut entry: Entry, node: &KdlNode, updated: &BTreeMap<String, String>) -> Entry {
    let source = nodes::argument(node, 0).unwrap_or_default();
    let target = nodes::argument(node, 1)
        .or_else(|| nodes::property(node, "id"))
        .or_else(|| nodes::property(node, "job"));

    if source == "folder" {
        entry.kind = EntryKind::CopiedFolder;
    }
    entry.source = source.to_owned();
    entry.name = entry_name(source, target, nodes::argument(node, 2));
    if source == "file" {
        entry.details = nodes::property(node, "path")
            .map(|path| ("path=", path.to_owned()))
            .into_iter()
            .collect();
    }
    entry.pinned = exact_pin(node).is_some();
    entry.follows_newest = follows_newest(source, node);
    entry.version = updated.get(&entry.name).cloned().or_else(|| {
        let written = nodes::property(node, "version").or_else(|| nodes::property(node, "tag"));

        written.map(str::to_owned)
    });

    if source == "modrinth" {
        entry.modrinth = Some(ModrinthRef {
            version_id: exact_pin(node)
                .filter(|pin| looks_like_version_id(pin))
                .map(str::to_owned),
            project: entry.name.clone(),
            loader: nodes::property(node, "loader").map(str::to_owned),
            ..ModrinthRef::default()
        });
    }

    entry
}
