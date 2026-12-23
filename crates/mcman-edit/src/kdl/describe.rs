use std::sync::LazyLock;

use kdl::KdlNode;
use mcman_kdl::{DescribedEntry, NodeDescription};
use mcman_model::manifest::Manifest;

use crate::{
    kdl::{fields, nodes},
    Field,
};

static MANIFEST: LazyLock<NodeDescription> = LazyLock::new(Manifest::describe);

pub fn blank_fields(node: &str) -> Vec<Field> {
    MANIFEST.child(node).map_or_else(Vec::new, |description| {
        fields::of(&KdlNode::new(node), &description)
    })
}

pub fn node_meaning(node: &str) -> Option<&'static str> {
    MANIFEST.child(node).map(|description| description.meaning)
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
