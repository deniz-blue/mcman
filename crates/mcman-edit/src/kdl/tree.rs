use std::collections::BTreeMap;

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{Errors, KdlNamedNode, KdlRead, NodeDescription};
use mcman_model::{
    addons::AddonMeta,
    manifest::{Group, Manifest, TargetMeta},
    platform::Platform,
};

use crate::{
    kdl::{
        describe, fields,
        line::entry_of,
        nodes,
        problems::{self, KdlProblem},
    },
    Entry, EntryField, EntryId, Folder, ListedIn, Row,
};

#[derive(Clone, Default)]
struct Inherited {
    folder: String,
    listed_in: ListedIn,
    platforms: Vec<Platform>,
}

struct Reading<'a> {
    updated: &'a BTreeMap<String, String>,
    problems: Vec<KdlProblem>,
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
    let mut fields = Vec::new();
    if let Some(meta) = describe::of_the_file().child(TargetMeta::NODE_NAME) {
        fields = fields::of(&KdlNode::new(TargetMeta::NODE_NAME), &meta);
        for node in root_metas(document.nodes()) {
            overlay(&mut fields, fields::of(node, &meta));
        }
    }
    let written = fields.iter().find(|field| field.name == "name");
    let written = written.and_then(|field| field.value.clone());
    let version = fields.iter().find(|field| field.name == "version");
    let row = Row::Pack {
        version: version.and_then(|field| field.value.clone()),
        fields,
        details: Vec::new(),
    };

    Entry::new(
        EntryId::of_the_pack(),
        written.unwrap_or_else(|| name.to_owned()),
        row,
    )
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
                let mut entry = entry_of(
                    node,
                    nodes::id_of(&indices),
                    description.as_ref(),
                    &inherited.platforms,
                );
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
        if let (Row::Addon(row), Some(number)) = (&mut entry.row, updated) {
            row.version = row.version.clone().with_number(number.clone());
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
            .filter(|problem| nodes::contains(node, problem.at))
            .find(|problem| {
                !lines_below
                    .iter()
                    .any(|line| nodes::contains(line, problem.at))
            })
            .map(|problem| problem.message.clone())
    }
}

fn dress(entry: &mut Entry, node: &KdlNode, inherited: &Inherited) {
    let meta = AddonMeta::read_node(node, &mut Errors::default());

    entry.side = meta.side;
    entry.overwrite = meta.overwrite;
    entry.folder.clone_from(&inherited.folder);
    if let Row::Addon(row) = &mut entry.row {
        row.listed_in = inherited.listed_in;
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
    if entry.group_header().is_some() {
        let group = Group::read_node(node, &mut Errors::default());
        inner.platforms.extend(platforms_of(&group));
    }
    if matches!(entry.row, Row::Folder(Folder::Package, _)) {
        inner.listed_in = ListedIn::Package;
    }
    if matches!(entry.row, Row::Include(..)) {
        inner.listed_in = ListedIn::Include;
    }
    inner.folder = entry.inner_folder();

    inner
}
