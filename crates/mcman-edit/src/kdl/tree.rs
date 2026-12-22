use std::collections::BTreeMap;

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{Errors, KdlMaybeRead};
use mcman_model::platform::Platform;

use crate::{
    kdl::{apply::exact_pin, nodes},
    Actions, Entry, EntryKind, ModrinthRef, PackHeader, Setting,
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
            _ => {}
        }
    }
}

fn add_platform(node: &KdlNode, header: &mut PackHeader) {
    match nodes::argument(node, 0) {
        Some("minecraft") => {
            header.minecraft = header
                .minecraft
                .take()
                .or_else(|| nodes::property(node, "version").map(str::to_owned));
        }
        Some(_) => {
            let platform = <Platform as KdlMaybeRead>::read(node, &mut Errors::default());
            for loader in platform.iter().flat_map(Platform::accepts) {
                if !header.loaders.iter().any(|known| known == loader) {
                    header.loaders.push((*loader).to_owned());
                }
            }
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
        "group" => Entry::new(id, EntryKind::Group, format!("group {first}").trim_end()),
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

    if entry.kind == EntryKind::Directory {
        let path = entry.name.trim_start_matches("./").trim_matches('/');
        inner.folder = match (inherited.folder.as_str(), path) {
            (folder, "." | "") => folder.to_owned(),
            ("", path) => path.to_owned(),
            (folder, path) => format!("{folder}/{path}"),
        };
    }

    inner
}

fn addon(mut entry: Entry, node: &KdlNode, updated: &BTreeMap<String, String>) -> Entry {
    let source = nodes::argument(node, 0).unwrap_or_default();
    let target = nodes::argument(node, 1)
        .or_else(|| nodes::property(node, "id"))
        .or_else(|| nodes::property(node, "job"));

    entry.source = source.to_owned();
    entry.name = match source {
        "download" => target
            .and_then(|url| url.trim_end_matches('/').rsplit('/').next())
            .unwrap_or(source)
            .to_owned(),
        _ => target.unwrap_or(source).to_owned(),
    };
    entry.pinned = exact_pin(node).is_some();
    entry.version = updated
        .get(&entry.name)
        .cloned()
        .or_else(|| nodes::property(node, "version").map(str::to_owned));

    if source == "modrinth" {
        entry.modrinth = Some(ModrinthRef {
            project: entry.name.clone(),
            loader: nodes::property(node, "loader").map(str::to_owned),
            ..ModrinthRef::default()
        });
    }

    entry
}
