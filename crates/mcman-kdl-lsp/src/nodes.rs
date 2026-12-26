use mcman_kdl::{
    loose::{LooseDocument, LooseNode},
    NodeDescription,
};

use crate::{cursor::node_at, NodeAt};

pub fn nodes(root: &NodeDescription, text: &str) -> Vec<NodeAt> {
    let loose = LooseDocument::parse(text);
    let mut found = Vec::new();
    collect(root, &loose.nodes, &mut found);

    found
}

fn collect(parent: &NodeDescription, nodes: &[LooseNode], found: &mut Vec<NodeAt>) {
    for node in nodes.iter().filter(|node| !node.disabled) {
        let Some((description, at)) = node_at(parent, node) else {
            continue;
        };
        found.push(at);
        collect(&description, node.children(), found);
    }
}
