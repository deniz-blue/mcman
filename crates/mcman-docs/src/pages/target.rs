use mcman_kdl::{AllowedValue, DescribedEntry, NodeDescription, ValueKind};

use crate::{
    markdown::{prose, table},
    pages::{lead, options_section, ExampleUses, ReferencePage},
};

const NODE: &str = "target";
const TYPE: &str = "type";

pub fn pages(node: &NodeDescription) -> Vec<ReferencePage> {
    let types = types_of(node).iter().map(|kind| type_page(node, kind));

    [overview(node)].into_iter().chain(types).collect()
}

fn types_of(node: &NodeDescription) -> &'static [AllowedValue] {
    node.entries
        .iter()
        .find_map(|entry| match entry.entry.values {
            ValueKind::OneOf(types) if entry.entry.name == TYPE => Some(types),
            _ => None,
        })
        .expect("`target` describes the types it takes")
}

fn overview(node: &NodeDescription) -> ReferencePage {
    let rows = types_of(node).iter().map(|kind| {
        vec![
            format!("[`{0}`](/reference/target/{0})", kind.name),
            prose(kind.meaning),
        ]
    });
    let shared: Vec<DescribedEntry> = node
        .entries
        .iter()
        .filter(|entry| entry.only_with.is_none() && entry.entry.name != TYPE)
        .copied()
        .collect();

    ReferencePage {
        key: NODE.to_owned(),
        file_stem: format!("{NODE}/index"),
        sidebar_name: NODE.to_owned(),
        title: format!("`{NODE}`"),
        lead: lead(node.meaning),
        details: format!(
            "## Types\n\n{}\n{}",
            table(&["Type", "Description"], rows),
            options_section(&shared)
        ),
        example_uses: ExampleUses::Node(NODE),
    }
}

fn type_page(node: &NodeDescription, kind: &AllowedValue) -> ReferencePage {
    let entries: Vec<DescribedEntry> = node
        .entries
        .iter()
        .filter(|entry| entry.argument_index().is_none() && entry.entry.name != TYPE)
        .filter(|entry| entry.only_with.is_none_or(|(_, value)| value == kind.name))
        .copied()
        .collect();

    ReferencePage {
        key: format!("{NODE}/{}", kind.name),
        file_stem: format!("{NODE}/{}", kind.name),
        sidebar_name: kind.name.to_owned(),
        title: format!("`{NODE} {TYPE}={}`", kind.name),
        lead: lead(kind.meaning),
        details: options_section(&entries),
        example_uses: ExampleUses::TargetType(kind.name),
    }
}
