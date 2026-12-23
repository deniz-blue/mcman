use std::collections::HashMap;

use kdl::KdlNode;
use mcman_model::{flat, manifest::Manifest};

use crate::{
    kdl::nodes::{self, id_of},
    EntryId,
};

fn ids_by_start(nodes: &[KdlNode], above: &mut Vec<usize>, found: &mut HashMap<usize, EntryId>) {
    for (index, node) in nodes.iter().enumerate() {
        above.push(index);
        found.insert(nodes::start(node), id_of(above));
        if let Some(children) = node.children() {
            ids_by_start(children.nodes(), above, found);
        }
        above.pop();
    }
}

pub fn entries_in_target(text: &str, target: &EntryId) -> Vec<EntryId> {
    let Ok(document) = nodes::document(text) else {
        return Vec::new();
    };
    let Ok(node) = nodes::node(&document, target) else {
        return Vec::new();
    };
    let (flat, _) = flat::from_manifest_collecting(&Manifest::read_text(text).manifest);
    let Some(reached) = flat
        .targets
        .iter()
        .find(|reached| reached.target.span.offset() == nodes::start(node))
    else {
        return Vec::new();
    };
    let mut ids = HashMap::new();
    ids_by_start(document.nodes(), &mut Vec::new(), &mut ids);
    let scope = &reached.scope;
    let includes = scope.includes.iter().map(|include| include.span);
    let addons = scope.addons().map(|(addon, _)| addon.span);
    let packages = scope.packages().map(|(package, _)| package.span);

    includes
        .chain(addons)
        .chain(packages)
        .filter_map(|span| ids.get(&span.offset()).cloned())
        .collect()
}
