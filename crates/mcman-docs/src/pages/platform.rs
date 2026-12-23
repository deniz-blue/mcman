use mcman_kdl::NodeDescription;

use crate::{
    markdown::{prose, table},
    pages::{lead, options_section, ExampleUses, ReferencePage},
};

const NODE: &str = "platform";

pub fn pages(node: &NodeDescription) -> Vec<ReferencePage> {
    let types = node.variants.iter().map(type_page);

    [overview(node)].into_iter().chain(types).collect()
}

fn overview(node: &NodeDescription) -> ReferencePage {
    let rows = node.variants.iter().map(|variant| {
        vec![
            format!("[`{0}`](/reference/platform/{0})", variant.name),
            prose(variant.meaning),
        ]
    });

    ReferencePage {
        key: NODE.to_owned(),
        file_stem: format!("{NODE}/index"),
        sidebar_name: NODE.to_owned(),
        title: format!("`{NODE}`"),
        lead: lead(node.meaning),
        details: format!("## Types\n\n{}", table(&["Type", "What it does"], rows)),
        example_uses: ExampleUses::Node(NODE),
    }
}

fn type_page(variant: &NodeDescription) -> ReferencePage {
    ReferencePage {
        key: format!("{NODE}/{}", variant.name),
        file_stem: format!("{NODE}/{}", variant.name),
        sidebar_name: variant.name.to_owned(),
        title: format!("`{NODE} {}`", variant.name),
        lead: lead(variant.meaning),
        details: options_section(&variant.entries),
        example_uses: ExampleUses::TypedNode {
            node: NODE,
            type_name: variant.name,
        },
    }
}
