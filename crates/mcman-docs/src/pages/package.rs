use mcman_kdl::NodeDescription;

use crate::{
    pages::{lead, node, ExampleUses, ReferencePage},
    properties::options,
};

const DOCUMENTED_ON_ITS_OWN: &str = "use";

pub fn page(package: &NodeDescription) -> ReferencePage {
    let mut page = node::page(package);
    page.details.push_str(&inner_nodes(package));
    page.example_uses = ExampleUses::Node("package");

    page
}

fn inner_nodes(parent: &NodeDescription) -> String {
    parent
        .children
        .iter()
        .filter(|child| child.name != DOCUMENTED_ON_ITS_OWN)
        .map(|child| {
            let node = child.describe();

            format!(
                "\n## `{}`\n\n{}\n\n{}{}",
                node.name,
                lead(node.meaning),
                options(&node.entries),
                inner_nodes(&node),
            )
        })
        .collect()
}
