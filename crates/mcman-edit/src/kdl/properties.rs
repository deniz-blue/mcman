use kdl::{KdlEntry, KdlNode, KdlValue};

use crate::kdl::nodes;

fn entry_named<'a>(node: &'a KdlNode, name: &str) -> Option<&'a KdlEntry> {
    node.entries()
        .iter()
        .find(|entry| entry.name().is_some_and(|found| found.value() == name))
}

fn written(name: &str, value: &KdlValue, quoted: bool) -> String {
    let entry = KdlEntry::new_prop(name, value.clone()).to_string();
    let entry = entry.trim().to_owned();

    match value {
        KdlValue::String(text) if quoted && !entry.ends_with('"') => format!("{name}=\"{text}\""),
        _ => entry,
    }
}

fn value_written(value: &KdlValue, quoted: bool) -> String {
    let entry = KdlEntry::new(value.clone()).to_string();
    let entry = entry.trim().to_owned();

    match value {
        KdlValue::String(text) if quoted && !entry.ends_with('"') => format!("\"{text}\""),
        _ => entry,
    }
}

fn without_entry(text: &str, entry: &KdlEntry) -> String {
    let start = entry.span().offset();
    let kept = text[..start].trim_end_matches([' ', '\t']).len();

    format!("{}{}", &text[..kept], &text[start + entry.span().len()..])
}

pub fn set_argument(text: &str, node: &KdlNode, index: usize, value: Option<KdlValue>) -> String {
    let mut positional = node.entries().iter().filter(|entry| entry.name().is_none());
    let count = positional.clone().count();
    let Some(entry) = positional.nth(index) else {
        return match value {
            Some(value) if index == count => {
                let last = node.entries().iter().rfind(|entry| entry.name().is_none());
                let at = last.map_or_else(
                    || nodes::start(node) + node.name().value().len(),
                    |entry| entry.span().offset() + entry.span().len(),
                );

                format!(
                    "{} {}{}",
                    &text[..at],
                    value_written(&value, false),
                    &text[at..]
                )
            }
            _ => text.to_owned(),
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
                value_written(&value, quoted),
                &text[end..]
            )
        }
        None => without_entry(text, entry),
    }
}

pub fn set_property(text: &str, node: &KdlNode, name: &str, value: Option<KdlValue>) -> String {
    let Some(entry) = entry_named(node, name) else {
        return match value {
            Some(value) => added(text, node, &written(name, &value, false)),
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
                written(name, &value, quoted),
                &text[end..]
            )
        }
        None => without_entry(text, entry),
    }
}

fn added(text: &str, node: &KdlNode, property: &str) -> String {
    let at = node.entries().last().map_or_else(
        || nodes::start(node) + node.name().value().len(),
        |entry| entry.span().offset() + entry.span().len(),
    );

    format!("{} {property}{}", &text[..at], &text[at..])
}
