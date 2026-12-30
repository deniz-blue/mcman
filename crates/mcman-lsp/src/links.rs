use mcman_kdl::KdlNode;
use mcman_kdl_lsp::{nodes, Document, Link as Clickable, NodeAt};
use mcman_model::{
    addons::AddonSource,
    manifest::{Line, Manifest},
    satisfies::exact_version,
    value::ModelValue,
};
use mcman_ops::editing::describe::describer;

use crate::lookups;

pub fn to_pages(document: &Document) -> Vec<Clickable> {
    nodes(&Manifest::describe(), &document.text)
        .iter()
        .flat_map(|node| pages(node, &document.text))
        .collect()
}

fn pages(node: &NodeAt, text: &str) -> Vec<Clickable> {
    let Some(addon) = text.get(node.range.clone()).and_then(used_on) else {
        return Vec::new();
    };

    node.written
        .iter()
        .filter(|written| !written.text.is_empty())
        .filter_map(|written| {
            let is_exact = exact_version(Some(&written.text)).is_some();
            let page = match lookups::value_of(written)? {
                ModelValue::AddonProject(_) => describer(&addon).offline_page(),
                ModelValue::AddonVersion(_) | ModelValue::AddonBuild(_) if is_exact => {
                    describer(&addon).offline_version_page()
                }
                _ => None,
            };

            Some(Clickable {
                range: written.range.clone(),
                target: page?,
            })
        })
        .collect()
}

fn used_on(line: &str) -> Option<AddonSource> {
    match Line::read(&line.parse::<KdlNode>().ok()?)? {
        Line::Use(addon) => Some(addon.source),
        _ => None,
    }
}
