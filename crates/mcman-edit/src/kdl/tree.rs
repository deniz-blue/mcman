use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{DecodeError, Errors, KdlNamedNode, KdlRead, NodeDescription};
use mcman_model::{
    addons::{Addon, AddonMeta},
    manifest::{Group, Line, ReadManifest, TargetMeta},
    platform::Platform,
};

use crate::{
    kdl::{
        describe, fields, header,
        line::{self, entry_of},
        nodes,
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
    problems: &'a [DecodeError],
    groups: HashMap<usize, &'a Group>,
}

pub fn entries(
    read: &ReadManifest,
    updated: &BTreeMap<String, String>,
    problems: &[DecodeError],
) -> Vec<Entry> {
    let mut groups = HashMap::new();
    groups_by_start(&read.manifest.root, &mut groups);
    let reading = Reading {
        updated,
        problems,
        groups,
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

fn groups_by_start<'a>(group: &'a Group, found: &mut HashMap<usize, &'a Group>) {
    for subgroup in &group.subgroups {
        found.insert(subgroup.span.offset(), &subgroup.value);
        groups_by_start(&subgroup.value, found);
    }
}

fn pack_fields(document: &KdlDocument) -> Vec<EntryField> {
    let Some(meta) = describe::of_the_file().child(TargetMeta::NODE_NAME) else {
        return Vec::new();
    };
    let mut fields = fields::of(&KdlNode::new(TargetMeta::NODE_NAME), &meta);
    for node in root_metas(document.nodes()) {
        overlay(&mut fields, fields::of(node, &meta));
    }

    fields
}

pub fn fields(document: &KdlDocument, id: &EntryId) -> Vec<EntryField> {
    if *id == EntryId::of_the_pack() {
        return pack_fields(document);
    }
    let Ok(chain) = nodes::chain(document, id) else {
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

pub fn details(document: &KdlDocument, id: &EntryId) -> Vec<(&'static str, String)> {
    nodes::node(document, id).map_or_else(|_| Vec::new(), line::details)
}

fn root_metas(nodes: &[KdlNode]) -> impl Iterator<Item = &KdlNode> {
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
                let group = self.groups.get(&nodes::start(node)).copied();
                self.update_version(&mut entry);
                inherited.mark(&mut entry, node, group);
                let of_its_variant =
                    description.map(|found| found.as_variant(nodes::argument(node, 0)));
                entry.children = self.list(
                    nodes::children(node),
                    of_its_variant.as_ref(),
                    &indices,
                    &inherited.below(&entry, group),
                );
                entry.problem = self.problem_of(node);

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

    fn problem_of(&self, node: &KdlNode) -> Option<String> {
        self.problems
            .iter()
            .filter(|problem| nodes::contains(node, problem.at.offset()))
            .find(|problem| {
                !nodes::children(node)
                    .iter()
                    .any(|line| nodes::contains(line, problem.at.offset()))
            })
            .map(|problem| problem.message.clone())
    }
}

impl Inherited {
    fn mark(&self, entry: &mut Entry, node: &KdlNode, group: Option<&Group>) {
        entry.meta = AddonMeta::read_node(node, &mut Errors::default());
        entry.folder.clone_from(&self.folder);
        entry.group_header = match group {
            Some(group) => Some(Arc::new(header::within(&self.platforms, group))),
            None => self.group_header.clone(),
        };
        if let Item::Addon(addon) = &mut entry.item {
            addon.listed_in = self.listed_in;
        }
    }

    fn below(&self, entry: &Entry, group: Option<&Group>) -> Inherited {
        let mut inner = self.clone();
        inner.group_header.clone_from(&entry.group_header);
        inner
            .platforms
            .extend(group.into_iter().flat_map(platforms_of));
        if let Item::Line(line) = &entry.item {
            match line {
                Line::Package(_) => inner.listed_in = ListedIn::Package,
                Line::Include(_) => inner.listed_in = ListedIn::Include,
                Line::Group(_)
                | Line::Directory { .. }
                | Line::Use(_)
                | Line::Platform(_)
                | Line::Target(_)
                | Line::Meta(_) => {}
            }
        }
        inner.folder = entry.inner_folder();

        inner
    }
}

fn platforms_of(group: &Group) -> Vec<Platform> {
    group
        .platforms
        .iter()
        .map(|found| found.value.clone())
        .collect()
}
