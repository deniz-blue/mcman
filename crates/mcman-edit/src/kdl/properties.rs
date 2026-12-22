use kdl::{KdlEntry, KdlNode};

use crate::kdl::nodes;

fn entry_named<'a>(node: &'a KdlNode, name: &str) -> Option<&'a KdlEntry> {
    node.entries()
        .iter()
        .find(|entry| entry.name().is_some_and(|found| found.value() == name))
}

fn written(name: &str, value: &str, quoted: bool) -> String {
    let entry = KdlEntry::new_prop(name, value).to_string();
    let entry = entry.trim().to_owned();

    match quoted && !entry.ends_with('"') {
        true => format!("{name}=\"{value}\""),
        false => entry,
    }
}

pub fn set_property(text: &str, node: &KdlNode, name: &str, value: Option<&str>) -> String {
    let Some(entry) = entry_named(node, name) else {
        return match value {
            Some(value) => added(text, node, &written(name, value, false)),
            None => text.to_owned(),
        };
    };
    let start = entry.span().offset();
    let end = start + entry.span().len();

    match value {
        Some(value) => {
            let quoted = text[start..end].ends_with('"');

            format!(
                "{}{}{}",
                &text[..start],
                written(name, value, quoted),
                &text[end..]
            )
        }
        None => {
            let kept = text[..start].trim_end_matches([' ', '\t']).len();

            format!("{}{}", &text[..kept], &text[end..])
        }
    }
}

fn added(text: &str, node: &KdlNode, property: &str) -> String {
    let at = node.entries().last().map_or_else(
        || nodes::start(node) + node.name().value().len(),
        |entry| entry.span().offset() + entry.span().len(),
    );

    format!("{} {property}{}", &text[..at], &text[at..])
}
