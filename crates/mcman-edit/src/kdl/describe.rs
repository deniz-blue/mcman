use std::sync::LazyLock;

use kdl::KdlNode;
use mcman_kdl::{DescribedEntry, KdlNamedNode, NodeDescription};
use mcman_model::{addons::Addon, manifest::Manifest};

use crate::{
    kdl::{fields, nodes},
    Entry, EntryField, Row,
};

static MANIFEST: LazyLock<NodeDescription> = LazyLock::new(Manifest::describe);
static NODES: LazyLock<Vec<NodeDescription>> = LazyLock::new(|| MANIFEST.reachable_nodes());

pub fn of_row(entry: &Entry) -> Option<&'static NodeDescription> {
    match entry.row {
        Row::Pack { .. } => Some(&MANIFEST),
        Row::File(_) | Row::OnDisk(_) => None,
        Row::Addon(_) => NODES.iter().find(|node| node.meaning == Addon::MEANING),
        Row::Folder(..) | Row::Setting(..) | Row::Include(..) => {
            NODES.iter().find(|node| node.name == entry.node_name())
        }
    }
}

pub fn blank_fields(node: &str) -> Vec<EntryField> {
    MANIFEST.child(node).map_or_else(Vec::new, |description| {
        fields::of(&KdlNode::new(node), &description)
    })
}

pub fn of_the_file() -> &'static NodeDescription {
    &MANIFEST
}

pub fn of_chain(chain: &[&KdlNode]) -> Option<NodeDescription> {
    let mut names = chain.iter().map(|node| node.name().value());
    let first = MANIFEST.child(names.next()?)?;

    names.try_fold(first, |parent, name| parent.child(name))
}

pub fn entries_of(node: &KdlNode, description: &NodeDescription) -> Vec<DescribedEntry> {
    let variant = (!description.variants.is_empty())
        .then(|| nodes::argument(node, 0))
        .flatten();

    description.entries_with(variant)
}
