use std::collections::BTreeMap;

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{Errors, KdlRead};
use mcman_model::{addons::AddonKind, addons::AddonMeta, manifest::Manifest};

use crate::{
    kdl::{
        line::entry_of,
        nodes,
        problems::{self, Problem},
    },
    Actions, Entry, EntryKind, Setting,
};

#[derive(Clone, Default)]
struct Inherited {
    side: Option<mcman_types::Side>,
    overwrite: Option<bool>,
    folder: String,
    in_package: bool,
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

    reading.list(read.document.nodes(), &[], &Inherited::default())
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
    fn list(&self, found: &[KdlNode], parent: &[usize], inherited: &Inherited) -> Vec<Entry> {
        found
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let indices: Vec<usize> = parent.iter().copied().chain([index]).collect();
                let mut entry = entry_of(node, nodes::id_of(&indices), inherited.in_package)?;
                if let Some(version) = self.updated_version(&entry) {
                    entry.version = Some(version.clone());
                }

                dress(&mut entry, node, inherited);
                let inner = inside(&entry, inherited);
                entry.children = self.list(children(node), &indices, &inner);
                entry.problem = self.problem_of(node, &entry);

                Some(entry)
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

fn dress(entry: &mut Entry, node: &KdlNode, inherited: &Inherited) {
    let is_group = entry.kind == EntryKind::Group;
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
        set_side: !is_group && entry.kind != EntryKind::Include && !inherited.in_package,
        update: entry.modrinth.is_some() && !inherited.in_package,
        pin: !inherited.in_package
            && matches!(
                entry.addon_kind(),
                Some(AddonKind::CurseForge | AddonKind::Hangar | AddonKind::GitHub)
            ),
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
