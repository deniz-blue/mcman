use std::sync::LazyLock;

use kdl::KdlNode;
use mcman_kdl::{DescribedEntry, KdlNamedNode, NodeDescription};
use mcman_model::{addons::Addon, manifest::Manifest};

use crate::{
    kdl::{fields, nodes},
    Entry, EntryField, Item,
};

static MANIFEST: LazyLock<NodeDescription> = LazyLock::new(Manifest::describe);
static NODES: LazyLock<Vec<NodeDescription>> = LazyLock::new(|| MANIFEST.reachable_nodes());
static ADDON: LazyLock<Option<NodeDescription>> =
    LazyLock::new(|| MANIFEST.child(Addon::NODE_NAME));

pub fn of_row(entry: &Entry) -> Option<&'static NodeDescription> {
    match entry.item {
        Item::Pack => Some(&MANIFEST),
        Item::OnDisk | Item::File => None,
        Item::Addon(_) => ADDON.as_ref(),
        Item::Line(_) | Item::Select(_) | Item::Folder | Item::AsWritten(_) => {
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
    let (first, below) = chain.split_first()?;
    let first = MANIFEST.child(first.name().value())?;

    below
        .iter()
        .zip(chain)
        .try_fold(first, |parent, (node, above)| {
            parent
                .as_variant(nodes::argument(above, 0))
                .child(node.name().value())
        })
}

pub fn entries_of(node: &KdlNode, description: &NodeDescription) -> Vec<DescribedEntry> {
    let variant = (!description.variants.is_empty())
        .then(|| nodes::argument(node, 0))
        .flatten();

    description.entries_with(variant)
}
