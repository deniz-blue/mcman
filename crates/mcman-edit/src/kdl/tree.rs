use std::{collections::BTreeMap, sync::Arc};

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{DecodeError, Errors, KdlNamedNode, KdlRead, NodeDescription};
use mcman_model::{
    addons::{Addon, AddonMeta},
    manifest::{Group, Line, Manifest, TargetMeta},
    platform::Platform,
};

use crate::{
    kdl::{
        describe, fields, header,
        line::{self, entry_of},
        nodes, problems,
    },
    Entry, EntryField, EntryId, Item, ListedIn, PackHeader,
};

#[derive(Clone, Default)]
struct Inherited {
    folder: String,
    listed_in: ListedIn,
    platforms: Vec<Platform>,
    group_header: Option<Arc<PackHeader>>,
}

struct Reading<'a> {
    updated: &'a BTreeMap<String, String>,
    problems: Vec<DecodeError>,
}

pub fn entries(text: &str, updated: &BTreeMap<String, String>) -> Vec<Entry> {
    let read = Manifest::read_text(text);
    let reading = Reading {
        updated,
        problems: problems::of(&read),
    };

    let at_the_root = Inherited {
        platforms: platforms_of(&read.manifest.root),
        ..Inherited::default()
    };

    reading.list(
        read.document.nodes(),
        Some(describe::of_the_file()),
        &[],
        &at_the_root,
    )
}

pub fn pack_entry(text: &str, name: &str) -> Entry {
    let fields = pack_fields(text);
    let written = |wanted: &str| {
        let field = fields.iter().find(|field| field.name == wanted);

        field.and_then(|field| field.value.clone())
    };
    let name = written("name").unwrap_or_else(|| name.to_owned());
    let mut entry = Entry::new(EntryId::of_the_pack(), name, Item::Pack);
    entry.version = written("version");

    entry
}

fn pack_fields(text: &str) -> Vec<EntryField> {
    let document = Manifest::read_text(text).document;
    let Some(meta) = describe::of_the_file().child(TargetMeta::NODE_NAME) else {
        return Vec::new();
    };
    let mut fields = fields::of(&KdlNode::new(TargetMeta::NODE_NAME), &meta);
    for node in root_metas(document.nodes()) {
        overlay(&mut fields, fields::of(node, &meta));
    }

    fields
}

pub fn fields(text: &str, id: &EntryId) -> Vec<EntryField> {
    if *id == EntryId::of_the_pack() {
        return pack_fields(text);
    }
    let document = Manifest::read_text(text).document;
    let Ok(chain) = nodes::chain(&document, id) else {
        return Vec::new();
    };
    let (Some(node), Some(description)) = (chain.last(), describe::of_chain(&chain)) else {
        return Vec::new();
    };

    match Line::read(node) {
        Some(Line::Use(addon)) => fields::of_source(&addon.source, node, &description),
        _ if description.name == Addon::NODE_NAME => Vec::new(),
        _ => fields::of(node, &description),
    }
}

pub fn details(text: &str, id: &EntryId) -> Vec<(&'static str, String)> {
    let document = Manifest::read_text(text).document;

    nodes::node(&document, id).map_or_else(|_| Vec::new(), line::details)
}

pub fn root_metas(nodes: &[KdlNode]) -> impl Iterator<Item = &KdlNode> {
    nodes
        .iter()
        .filter(|node| node.name().value() == TargetMeta::NODE_NAME)
}

fn overlay(fields: &mut Vec<EntryField>, over: Vec<EntryField>) {
    for field in over.into_iter().filter(|field| field.value.is_some()) {
        match fields.iter_mut().find(|known| known.name == field.name) {
            Some(known) => known.value = field.value,
            None => fields.push(field),
        }
    }
}

pub fn has_project(entries: &[Entry], name: &str) -> bool {
    Entry::walk(entries).any(|entry| entry.name == name && entry.modrinth().is_some())
}

fn children(node: &KdlNode) -> &[KdlNode] {
    node.children().map(KdlDocument::nodes).unwrap_or_default()
}

impl Reading<'_> {
    fn list(
        &self,
        found: &[KdlNode],
        parent: Option<&NodeDescription>,
        above: &[usize],
        inherited: &Inherited,
    ) -> Vec<Entry> {
        let is_the_pack_row =
            |node: &KdlNode| above.is_empty() && node.name().value() == TargetMeta::NODE_NAME;

        found
            .iter()
            .enumerate()
            .filter(|(_, node)| !is_the_pack_row(node))
            .map(|(index, node)| {
                let indices: Vec<usize> = above.iter().copied().chain([index]).collect();
                let description = parent.and_then(|parent| parent.child(node.name().value()));
                let mut entry = entry_of(node, nodes::id_of(&indices), description.as_ref());
                self.update_version(&mut entry);
                dress(&mut entry, node, inherited);
                let inner = inside(&entry, node, inherited);
                let of_its_variant =
                    description.map(|found| found.as_variant(nodes::argument(node, 0)));
                entry.children =
                    self.list(children(node), of_its_variant.as_ref(), &indices, &inner);
                entry.problem = self.problem_of(node, &entry);

                entry
            })
            .collect()
    }

    fn update_version(&self, entry: &mut Entry) {
        let updated = self.updated.get(&entry.name);
        if let Some(number) = updated.filter(|_| matches!(entry.item, Item::Addon(_))) {
            entry.version = Some(number.clone());
        }
    }

    fn problem_of(&self, node: &KdlNode, entry: &Entry) -> Option<String> {
        let lines_below: Vec<&KdlNode> = entry
            .children
            .iter()
            .filter_map(|child| nodes::indices(&child.id).ok()?.pop())
            .filter_map(|index| children(node).get(index))
            .collect();

        self.problems
            .iter()
            .filter(|problem| nodes::contains(node, problem.at.offset()))
            .find(|problem| {
                !lines_below
                    .iter()
                    .any(|line| nodes::contains(line, problem.at.offset()))
            })
            .map(|problem| problem.message.clone())
    }
}

fn dress(entry: &mut Entry, node: &KdlNode, inherited: &Inherited) {
    entry.meta = AddonMeta::read_node(node, &mut Errors::default());
    entry.folder.clone_from(&inherited.folder);
    entry.group_header.clone_from(&inherited.group_header);
    if let Item::Addon(addon) = &mut entry.item {
        addon.listed_in = inherited.listed_in;
    }
    if entry.is_a_group() {
        let group = Group::read_node(node, &mut Errors::default());
        let header = header::within(&inherited.platforms, &group);
        entry.group_header = Some(Arc::new(header));
    }
}

fn platforms_of(group: &Group) -> Vec<Platform> {
    group
        .platforms
        .iter()
        .map(|found| found.value.clone())
        .collect()
}

fn inside(entry: &Entry, node: &KdlNode, inherited: &Inherited) -> Inherited {
    let mut inner = inherited.clone();
    inner.group_header.clone_from(&entry.group_header);
    if let Item::Line(line) = &entry.item {
        match line {
            Line::Group(_) => {
                let group = Group::read_node(node, &mut Errors::default());
                inner.platforms.extend(platforms_of(&group));
            }
            Line::Package(_) => inner.listed_in = ListedIn::Package,
            Line::Include(_) => inner.listed_in = ListedIn::Include,
            Line::Directory { .. }
            | Line::Use(_)
            | Line::Platform(_)
            | Line::Target(_)
            | Line::Meta(_) => {}
        }
    }
    inner.folder = entry.inner_folder();

    inner
}
