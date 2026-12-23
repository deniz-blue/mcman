use mcman_kdl::NodeDescription;

use crate::{
    markdown::{prose, table},
    pages::{lead, links, options_section, ExampleUses, ReferencePage},
};

pub fn manifest_page(root: &NodeDescription) -> ReferencePage {
    let rows = root
        .children
        .iter()
        .map(|child| vec![links::node_link(child.name), prose(child.meaning)]);

    ReferencePage {
        key: "manifest".to_owned(),
        file_stem: "manifest".to_owned(),
        sidebar_name: "mcman.kdl".to_owned(),
        title: "`mcman.kdl`".to_owned(),
        lead: "The file that says what mcman builds, written in [KDL](https://kdl.dev/)."
            .to_owned(),
        details: format!("## Nodes\n\n{}", table(&["Node", "What it does"], rows)),
        example_uses: ExampleUses::Node("target"),
    }
}

pub fn page(node: &NodeDescription) -> ReferencePage {
    ReferencePage {
        key: node.name.to_owned(),
        file_stem: node.name.to_owned(),
        sidebar_name: node.name.to_owned(),
        title: format!("`{}`", node.name),
        lead: lead(node.meaning),
        details: options_section(&node.entries),
        example_uses: ExampleUses::Node(node.name),
    }
}
