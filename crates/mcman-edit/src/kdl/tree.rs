use std::{collections::BTreeMap, sync::Arc};

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{Errors, KdlNamedNode, KdlRead, NodeDescription};
use mcman_model::{
    addons::AddonKind,
    addons::AddonMeta,
    manifest::{Group, Manifest, TargetMeta},
    platform::Platform,
};

use crate::{
    kdl::{
        describe, fields, header,
        line::entry_of,
        nodes,
        problems::{self, Problem},
    },
    Actions, Entry, EntryId, EntryKind, Field, PackHeader, Setting,
};

#[derive(Clone, Default)]
struct Inherited {
    side: Option<mcman_types::Side>,
    overwrite: Option<bool>,
    folder: String,
    in_package: bool,
    platforms: Vec<Platform>,
    header_here: Option<Arc<PackHeader>>,
}

struct Reading<'a> {
    updated: &'a BTreeMap<String, String>,
    problems: Vec<Problem>,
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
    let document = Manifest::read_text(text).document;
    let mut entry = Entry::new(EntryId::of_the_pack(), EntryKind::Pack, name);
    let Some(meta) = describe::of_the_file().child(TargetMeta::NODE_NAME) else {
        return entry;
    };
    let blank = KdlNode::new(TargetMeta::NODE_NAME);
    entry.fields = fields::of(&blank, &meta);

    for node in root_metas(document.nodes()) {
        overlay(&mut entry.fields, fields::of(node, &meta));
    }
    if let Some(name) = entry.field("name").and_then(|field| field.value.clone()) {
        entry.name = name;
    }
    entry.version = entry.field("version").and_then(|field| field.value.clone());
    entry.takes = describe::of_the_file()
        .children
        .iter()
        .map(|child| child.name)
        .collect();

    entry
}

pub fn root_metas(nodes: &[KdlNode]) -> impl Iterator<Item = &KdlNode> {
    nodes
        .iter()
        .filter(|node| node.name().value() == TargetMeta::NODE_NAME)
}

fn overlay(fields: &mut Vec<Field>, over: Vec<Field>) {
    for field in over.into_iter().filter(|field| field.value.is_some()) {
        match fields.iter_mut().find(|known| known.name == field.name) {
            Some(known) => known.value = field.value,
            None => fields.push(field),
        }
    }
}

pub fn has_project(entries: &[Entry], name: &str) -> bool {
    entries.iter().any(|entry| {
        entry.name == name && entry.modrinth.is_some() || has_project(&entry.children, name)
    })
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
                if let Some(version) = self.updated_version(&entry) {
                    entry.version = Some(version.clone());
                }

                dress(&mut entry, node, description.as_ref(), inherited);
                let inner = inside(&entry, node, inherited);
                entry.header_here = inner.header_here.clone();
                let of_its_variant =
                    description.map(|found| found.as_variant(nodes::argument(node, 0)));
                entry.children =
                    self.list(children(node), of_its_variant.as_ref(), &indices, &inner);
                entry.problem = self.problem_of(node, &entry);

                entry
            })
            .collect()
    }

    fn updated_version(&self, entry: &Entry) -> Option<&String> {
        entry.addon_kind()?;

        self.updated.get(&entry.name)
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
            .filter(|problem| nodes::contains(node, problem.at))
            .find(|problem| {
                !lines_below
                    .iter()
                    .any(|line| nodes::contains(line, problem.at))
            })
            .map(|problem| problem.message.clone())
    }
}

fn dress(
    entry: &mut Entry,
    node: &KdlNode,
    description: Option<&NodeDescription>,
    inherited: &Inherited,
) {
    let takes_a_side = description.is_some_and(|description| {
        describe::entries_of(node, description)
            .iter()
            .any(|entry| entry.entry.name == AddonMeta::SIDE_PROPERTY)
    });
    let meta = AddonMeta::read_node(node, &mut Errors::default());

    entry.side = Setting {
        own: meta.side,
        inherited: inherited.side,
    };
    entry.overwrite = Setting {
        own: meta.overwrite,
        inherited: inherited.overwrite,
    };
    entry.folder = inherited.folder.clone();
    entry.actions = Actions {
        remove: true,
        relocate: true,
        set_side: takes_a_side,
        update: entry.modrinth.is_some() && !inherited.in_package,
        pin: !inherited.in_package
            && matches!(
                entry.addon_kind(),
                Some(
                    AddonKind::CurseForge
                        | AddonKind::Hangar
                        | AddonKind::Spigot
                        | AddonKind::GitHub
                )
            ),
    };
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
    if entry.kind == EntryKind::Group {
        let group = Group::read_node(node, &mut Errors::default());
        let header_here = header::within(&inherited.platforms, &group);
        inner.header_here = Some(Arc::new(header_here));
        inner.platforms.extend(platforms_of(&group));
    }
    inner.side = entry.side.own.or(inherited.side);
    inner.overwrite = entry.overwrite.own.or(inherited.overwrite);
    inner.in_package |= entry.kind == EntryKind::Package;

    inner.folder = entry.inner_folder();

    inner
}
