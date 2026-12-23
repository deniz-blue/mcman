use mcman_kdl::NodeDescription;

use crate::{
    markdown::{prose, table},
    pages::{lead, options_section, ExampleUses, ReferencePage},
};

const NODE: &str = "include";

pub fn pages(node: &NodeDescription) -> Vec<ReferencePage> {
    let formats = node.variants.iter().map(format_page);

    [overview(node)].into_iter().chain(formats).collect()
}

fn overview(node: &NodeDescription) -> ReferencePage {
    let rows = node.variants.iter().map(|variant| {
        vec![
            format!("[`{0}`](/reference/include/{0})", variant.name),
            prose(variant.meaning),
        ]
    });

    ReferencePage {
        key: NODE.to_owned(),
        file_stem: format!("{NODE}/index"),
        sidebar_name: NODE.to_owned(),
        title: format!("`{NODE}`"),
        lead: lead(node.meaning),
        details: format!("## Formats\n\n{}", table(&["Format", "What it does"], rows)),
        example_uses: ExampleUses::Node(NODE),
    }
}

fn format_page(variant: &NodeDescription) -> ReferencePage {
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
