use mcman_kdl::{DescribedEntry, NodeDescription, ValueKind};

use crate::{
    markdown::{prose, table},
    pages::{lead, options_section, ExampleUses, ReferencePage},
};

const NODE: &str = "use";
const OVERWRITE: &str = "meta:overwrite";
const YOUR_OWN_FILES: [&str; 2] = ["file", "folder"];
const FOLDERS: &str = "## Mods and plugins

In `mods/` you get builds for mod loaders, and in `plugins/` builds for plugin servers. \
Anywhere else, a project that has both is refused until you move it there or set `loader=`.
";

pub fn pages(node: &NodeDescription) -> Vec<ReferencePage> {
    let common: Vec<DescribedEntry> = node
        .entries
        .iter()
        .filter(|entry| !matches!(entry.entry.values, ValueKind::Variant))
        .copied()
        .collect();
    let types = node
        .variants
        .iter()
        .map(|variant| type_page(variant, &common));

    [overview(node, &common)].into_iter().chain(types).collect()
}

fn overview(node: &NodeDescription, common: &[DescribedEntry]) -> ReferencePage {
    let rows = node.variants.iter().map(|variant| {
        vec![
            format!("[`{0}`](/reference/use/{0})", variant.name),
            prose(variant.meaning),
        ]
    });

    ReferencePage {
        key: NODE.to_owned(),
        file_stem: format!("{NODE}/index"),
        sidebar_name: NODE.to_owned(),
        title: format!("`{NODE}`"),
        lead: lead(node.meaning),
        details: format!(
            "## Types\n\n{}\n{FOLDERS}\n{}",
            table(&["Type", "Description"], rows),
            options_section(common),
        ),
        example_uses: ExampleUses::Node(NODE),
    }
}

fn type_page(variant: &NodeDescription, common: &[DescribedEntry]) -> ReferencePage {
    let brings_your_files = YOUR_OWN_FILES.contains(&variant.name);
    let mut entries = variant.entries.clone();
    entries.extend(
        common
            .iter()
            .filter(|entry| brings_your_files || entry.entry.name != OVERWRITE),
    );

    ReferencePage {
        key: format!("{NODE}/{}", variant.name),
        file_stem: format!("{NODE}/{}", variant.name),
        sidebar_name: variant.name.to_owned(),
        title: format!("`{NODE} {}`", variant.name),
        lead: lead(variant.meaning),
        details: options_section(&entries),
        example_uses: ExampleUses::TypedNode {
            node: NODE,
            type_name: variant.name,
        },
    }
}
