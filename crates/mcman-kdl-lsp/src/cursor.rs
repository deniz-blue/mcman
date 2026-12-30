use std::ops::Range;

use mcman_kdl::{
    loose::{tokens, LooseDocument, LooseEntry, LooseNode, TokenKind},
    NodeDescription,
};

use crate::{NodeAt, Written};

pub enum CursorTarget<'a> {
    NodeName(Option<&'a LooseNode>),
    PropertyName {
        node: &'a LooseNode,
        typed: Range<usize>,
    },
    Value(ValueAt<'a>),
}

pub struct ValueAt<'a> {
    pub node: &'a LooseNode,
    pub key: Option<&'a str>,
    pub index: usize,
    pub typed: Range<usize>,
}

pub struct Cursor<'a> {
    pub ancestors: Vec<&'a LooseNode>,
    pub target: CursorTarget<'a>,
}

impl<'a> Cursor<'a> {
    pub fn find(document: &'a LooseDocument, text: &str, offset: usize) -> Option<Self> {
        if is_in_comment(text, offset) {
            return None;
        }

        let nodes = document.walk();
        let on_line = nodes
            .iter()
            .rev()
            .find(|(_, node)| node.name.range.start <= offset && offset <= node.header_end);

        if let Some((ancestors, node)) = on_line {
            return Some(Self {
                ancestors: ancestors.clone(),
                target: target_in_header(node, offset),
            });
        }

        let inside = nodes.iter().rev().find(|(_, node)| {
            node.block.as_ref().is_some_and(|block| {
                block.open < offset && block.close.is_none_or(|close| offset <= close)
            })
        });
        let ancestors = inside.map_or_else(Vec::new, |(ancestors, node)| {
            ancestors.iter().copied().chain([*node]).collect()
        });

        Some(Self {
            ancestors,
            target: CursorTarget::NodeName(None),
        })
    }

    pub fn enclosing(&self, root: NodeDescription) -> Option<NodeDescription> {
        self.ancestors
            .iter()
            .try_fold(root, |parent, node| Some(described_in(&parent, node)?.0))
    }
}

fn target_in_header(node: &LooseNode, offset: usize) -> CursorTarget<'_> {
    if offset <= node.name.range.end {
        return CursorTarget::NodeName(Some(node));
    }

    let before: Vec<&LooseEntry> = node
        .entries
        .iter()
        .filter(|entry| entry.range.start < offset)
        .collect();
    let arguments = |entries: &[&LooseEntry]| {
        entries
            .iter()
            .filter(|entry| entry.key.is_none() && !entry.disabled)
            .count()
    };
    let touching = before.last().filter(|entry| {
        let waits_for_value = entry.key.is_some() && entry.value.is_none();
        offset <= entry.range.end || waits_for_value
    });

    let Some(entry) = touching else {
        return CursorTarget::Value(ValueAt {
            node,
            key: None,
            index: arguments(&before),
            typed: offset..offset,
        });
    };

    match &entry.key {
        Some(key) if offset <= key.range.end => CursorTarget::PropertyName {
            node,
            typed: key.range.clone(),
        },
        Some(key) => CursorTarget::Value(ValueAt {
            node,
            key: Some(&key.text),
            index: 0,
            typed: entry
                .value
                .as_ref()
                .map_or(offset..offset, |value| value.range.clone()),
        }),
        None => CursorTarget::Value(ValueAt {
            node,
            key: None,
            index: arguments(&before[..before.len() - 1]),
            typed: entry.range.clone(),
        }),
    }
}

fn is_in_comment(text: &str, offset: usize) -> bool {
    tokens(text).iter().any(|token| {
        let inside = token.range.start < offset && offset <= token.range.end;

        match token.kind {
            TokenKind::LineComment => inside,
            TokenKind::BlockComment { terminated } => {
                inside && (offset < token.range.end || !terminated)
            }
            _ => false,
        }
    })
}

fn described_in(
    parent: &NodeDescription,
    node: &LooseNode,
) -> Option<(NodeDescription, Option<String>)> {
    let described = parent.child(&node.name.text)?;
    let variant = (!described.variants.is_empty())
        .then(|| node.argument(0))
        .flatten()
        .map(|word| word.text.clone());

    Some((described.as_variant(variant.as_deref()), variant))
}

pub fn node_at(parent: &NodeDescription, node: &LooseNode) -> Option<(NodeDescription, NodeAt)> {
    let (description, variant) = described_in(parent, node)?;
    let entries = description.entries_with(variant.as_deref());
    let mut arguments = 0;
    let mut written = Vec::new();

    for entry in node.entries.iter().filter(|entry| !entry.disabled) {
        let Some(value) = &entry.value else { continue };
        let described = if let Some(key) = &entry.key {
            entries
                .iter()
                .find(|known| known.is_property() && known.entry.name == key.text)
        } else {
            let index = arguments;
            arguments += 1;
            entries
                .iter()
                .find(|known| known.argument_index() == Some(index))
        };

        if let Some(described) = described {
            written.push(Written {
                entry: described.entry,
                text: value.text.clone(),
                range: value.range.clone(),
            });
        }
    }

    let at = NodeAt {
        name: node.name.text.clone(),
        variant,
        range: node.range.clone(),
        written,
    };

    Some((description, at))
}
