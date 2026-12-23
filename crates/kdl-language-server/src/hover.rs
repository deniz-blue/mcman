use std::ops::Range;

use mcman_kdl::{
    loose::{LooseDocument, LooseNode},
    DescribedEntry, NodeDescription, ValueKind,
};

use crate::{
    cursor::{node_at, Cursor, Target},
    Document, NodeAt, Place,
};

pub struct Hovered {
    pub range: Range<usize>,
    pub text: String,
    pub ask: Option<Place>,
}

pub fn hover(root: NodeDescription, document: &Document, offset: usize) -> Option<Hovered> {
    let text = &*document.text;
    let after_first = text
        .get(offset..)
        .and_then(|rest| rest.chars().next())
        .filter(|next| !next.is_whitespace())
        .map_or(offset, |next| offset + next.len_utf8());
    let loose = LooseDocument::parse(text);
    let cursor = Cursor::find(&loose, text, after_first)?;
    let parent = cursor.enclosing(root)?;

    match cursor.target {
        Target::NodeName(node) => {
            let node = node?;
            let description = parent.child(&node.name.text)?;

            Some(Hovered {
                range: node.name.range.clone(),
                text: about_node(&description),
                ask: None,
            })
        }
        Target::PropertyName { node, typed } => {
            let (description, at) = node_at(&parent, node)?;
            let key = text.get(typed.clone())?;
            let entry = described(&description, &at, Some(key), 0)?;

            Some(Hovered {
                range: typed,
                text: about(entry.entry.name, &entry.entry.meaning_with_default()),
                ask: None,
            })
        }
        Target::Value {
            node,
            key,
            index,
            typed,
        } => hover_value(&parent, node, key, index, typed),
    }
}

fn hover_value(
    parent: &NodeDescription,
    node: &LooseNode,
    key: Option<&str>,
    index: usize,
    typed: Range<usize>,
) -> Option<Hovered> {
    let (description, at) = node_at(parent, node)?;
    let entry = described(&description, &at, key, index)?;
    let written = at
        .written
        .iter()
        .find(|written| written.range == typed)?
        .text
        .clone();
    let text = match entry.entry.values {
        ValueKind::Variant => about_node(description.variant(&written)?),
        ValueKind::OneOf(choices) => {
            let chosen = choices.iter().find(|choice| choice.name == written);
            let meaning = chosen.map_or_else(
                || entry.entry.meaning_with_default(),
                |choice| choice.meaning.to_owned(),
            );

            about(&written, &meaning)
        }
        _ => about(entry.entry.name, &entry.entry.meaning_with_default()),
    };
    let ask = matches!(entry.entry.values, ValueKind::Domain(_)).then(|| Place {
        node: at.clone(),
        entry: entry.entry,
        typed: written,
    });

    Some(Hovered {
        range: typed,
        text,
        ask,
    })
}

fn described(
    description: &NodeDescription,
    at: &NodeAt,
    key: Option<&str>,
    index: usize,
) -> Option<DescribedEntry> {
    description
        .entries_with(at.variant.as_deref())
        .into_iter()
        .find(|entry| match key {
            Some(key) => entry.is_property() && entry.entry.name == key,
            None => entry.argument_index() == Some(index),
        })
}

fn about(name: &str, meaning: &str) -> String {
    format!("**{name}**\n\n{meaning}")
}

fn about_node(node: &NodeDescription) -> String {
    let mut text = about(node.name, node.meaning);
    let properties: Vec<String> = node
        .entries
        .iter()
        .filter(|entry| entry.is_property())
        .map(|entry| {
            format!(
                "- `{}`: {}",
                entry.entry.name,
                entry.entry.meaning_with_default()
            )
        })
        .collect();

    if !properties.is_empty() {
        text.push_str("\n\n");
        text.push_str(&properties.join("\n"));
    }

    text
}
