use kdl::{KdlIdentifier, KdlNode, KdlValue};
use mcman_kdl::{DescribedEntry, KdlNamedNode, Position, ValueKind};
use mcman_model::manifest::TargetMeta;

use crate::{
    kdl::{
        blocks, describe, fields, nodes,
        properties::{set_argument, set_property},
        tree::root_metas,
    },
    EditError, EntryId,
};

pub fn with_field(
    text: &str,
    id: &EntryId,
    name: &str,
    value: Option<KdlValue>,
) -> Result<String, EditError> {
    if *id == EntryId::of_the_pack() {
        return with_pack_field(text, name, value);
    }
    let (node_entries, position) = {
        let document = nodes::document(text)?;
        let chain = nodes::chain(&document, id)?;
        let node = chain.last().copied().ok_or(EditError::NoSuchEntry)?;
        let entries = describe::of_chain(&chain)
            .map(|description| describe::entries_of(node, &description))
            .unwrap_or_default();
        let described = entries.iter().find(|entry| entry.entry.name == name);
        let position = described.map_or(Position::Property, |entry| entry.position);

        (entries, position)
    };
    let is_written = value.is_some();
    let edited = set_at(text, id, name, position, value)?;
    if edited == text {
        return Ok(edited);
    }
    let is_a_kind_of_node = node_entries
        .iter()
        .any(|entry| entry.entry.name == name && matches!(entry.entry.values, ValueKind::Variant));

    if is_a_kind_of_node {
        without_properties(&edited, id, |_, property| !property.starts_with("meta:"))
    } else {
        without_properties(&edited, id, |node, property| {
            !still_applies(node, property, &node_entries)
                || is_written && cannot_be_written_together(&node_entries, name, property)
        })
    }
}

fn set_at(
    text: &str,
    id: &EntryId,
    name: &str,
    position: Position,
    value: Option<KdlValue>,
) -> Result<String, EditError> {
    let document = nodes::document(text)?;
    let node = nodes::node(&document, id)?;

    Ok(match position {
        Position::Argument(index) => set_argument(text, node, index, value),
        Position::ArgumentOrProperty(index) if node.get(name).is_none() => {
            set_argument(text, node, index, value)
        }
        _ => set_property(text, node, name, value),
    })
}

fn cannot_be_written_together(entries: &[DescribedEntry], one: &str, other: &str) -> bool {
    entries.iter().any(|described| {
        let names = (described.entry.name, described.entry.instead_of);

        names == (one, Some(other)) || names == (other, Some(one))
    })
}

fn still_applies(node: &KdlNode, property: &str, entries: &[DescribedEntry]) -> bool {
    entries
        .iter()
        .find(|entry| entry.entry.name == property)
        .is_none_or(|entry| fields::applies(node, entry, entries))
}

fn without_properties(
    text: &str,
    id: &EntryId,
    is_dropped: impl Fn(&KdlNode, &str) -> bool,
) -> Result<String, EditError> {
    let mut text = text.to_owned();

    loop {
        let document = nodes::document(&text)?;
        let node = nodes::node(&document, id)?;
        let dropped = node
            .entries()
            .iter()
            .filter_map(|entry| entry.name())
            .map(KdlIdentifier::value)
            .find(|name| is_dropped(node, name));
        let Some(name) = dropped else {
            return Ok(text);
        };
        text = set_property(&text, node, name, None);
    }
}

fn with_pack_field(text: &str, name: &str, value: Option<KdlValue>) -> Result<String, EditError> {
    let document = nodes::document(text)?;
    let writes_it = root_metas(document.nodes())
        .filter(|node| node.get(name).is_some())
        .last();

    if let Some(node) = writes_it.or_else(|| root_metas(document.nodes()).next()) {
        return Ok(set_property(text, node, name, value));
    }
    let Some(value) = value else {
        return Ok(text.to_owned());
    };
    let empty = format!("{}\n", TargetMeta::NODE_NAME);
    let at = match document.nodes().first() {
        Some(first) => blocks::block(text, first)?.start,
        None => text.len(),
    };
    let with_meta = format!("{}{empty}{}", &text[..at], &text[at..]);
    let document = nodes::document(&with_meta)?;
    let node = root_metas(document.nodes())
        .next()
        .ok_or(EditError::NoSuchEntry)?;

    Ok(set_property(&with_meta, node, name, Some(value)))
}
