use mcman_kdl::{DescribedEntry, NodeDescription};

use crate::{
    markdown::{prose, table},
    pages::{lead, options_section, package::inner_nodes, ExampleUses, ReferencePage},
};

const NODE: &str = "include";
const PACK_PATH: &str = "path";

pub fn page(include: &NodeDescription) -> ReferencePage {
    let sources = include.variants.iter().map(|source| {
        vec![
            format!("[`{0}`](/reference/use/{0})", source.name),
            prose(source.meaning),
        ]
    });
    let pack_path: Vec<DescribedEntry> = include
        .variants
        .iter()
        .flat_map(|source| &source.entries)
        .find(|described| described.entry.name == PACK_PATH)
        .into_iter()
        .copied()
        .collect();

    ReferencePage {
        key: NODE.to_owned(),
        file_stem: format!("{NODE}/index"),
        sidebar_name: NODE.to_owned(),
        title: format!("`{NODE}`"),
        lead: lead(include.meaning),
        details: format!(
            "## Sources\n\nWritten as in [`use`](/reference/use/).\n\n{}\n{}{}",
            table(&["Source", "Description"], sources),
            options_section(&pack_path),
            inner_nodes(include),
        ),
        example_uses: ExampleUses::Node(NODE),
    }
}
