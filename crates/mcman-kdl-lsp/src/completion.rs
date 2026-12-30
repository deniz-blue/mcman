use std::ops::Range;

use mcman_kdl::{loose::LooseDocument, DescribedEntry, NodeDescription, ValueKind};

use crate::{
    cursor::{node_at, Cursor, CursorTarget, ValueAt},
    edits::property_snippet,
    files, CompletionSite, Document, NodeAt, Suggestion, SuggestionKind,
};

pub struct Completion {
    pub typed: Range<usize>,
    pub known: Vec<Suggestion>,
    pub ask: Option<CompletionSite>,
}

impl Completion {
    fn of(typed: Range<usize>, known: Vec<Suggestion>) -> Self {
        Self {
            typed,
            known,
            ask: None,
        }
    }
}

pub fn complete(root: NodeDescription, document: &Document, offset: usize) -> Option<Completion> {
    let loose = LooseDocument::parse(&document.text);
    let cursor = Cursor::find(&loose, &document.text, offset)?;
    let parent = cursor.enclosing(root)?;

    match cursor.target {
        CursorTarget::NodeName(node) => {
            let typed = node.map_or(offset..offset, |node| node.name.range.clone());

            Some(Completion::of(typed, node_names(&parent)))
        }
        CursorTarget::PropertyName { node, typed } => {
            let (description, at) = node_at(&parent, node)?;

            Some(Completion::of(typed, property_names(&description, &at)))
        }
        CursorTarget::Value(at) => value(&parent, document, at),
    }
}

fn value(
    parent: &NodeDescription,
    document: &Document,
    ValueAt {
        node,
        key,
        index,
        typed,
    }: ValueAt<'_>,
) -> Option<Completion> {
    let (description, at) = node_at(parent, node)?;
    let entries = description.entries_with(at.variant.as_deref());
    let expected = entries.iter().find(|entry| match key {
        Some(key) => entry.is_property() && entry.entry.name == key,
        None => entry.argument_index() == Some(index),
    });
    let written = document.text.get(typed.clone()).unwrap_or_default();
    let prefix = written.trim_start_matches('#').trim_matches('"').to_owned();
    let mut completion = Completion::of(typed, Vec::new());

    if let Some(expected) = expected {
        completion.known = values(&description, expected, document, &prefix);
        if matches!(expected.entry.values, ValueKind::Domain(_)) {
            completion.ask = Some(CompletionSite {
                node: at.clone(),
                entry: expected.entry,
                typed: prefix,
            });
        }
    }

    let must_be_value = expected.is_some_and(|entry| entry.required);
    if key.is_none() && !must_be_value && !written.starts_with('"') {
        completion.known.extend(property_names(&description, &at));
    }

    Some(completion)
}

fn values(
    description: &NodeDescription,
    expected: &DescribedEntry,
    document: &Document,
    prefix: &str,
) -> Vec<Suggestion> {
    let named = |name: &str, meaning: &str| Suggestion {
        label: name.to_owned(),
        value: name.to_owned(),
        description: Some(meaning.to_owned()),
        ..Suggestion::default()
    };

    match expected.entry.values {
        ValueKind::Variant => description
            .variants
            .iter()
            .map(|variant| named(variant.name, variant.meaning))
            .collect(),
        ValueKind::OneOf(choices) => choices
            .iter()
            .map(|choice| named(choice.name, choice.meaning))
            .collect(),
        ValueKind::Boolean => ["#true", "#false"]
            .map(|boolean| named(boolean, expected.entry.meaning))
            .to_vec(),
        ValueKind::Path(wanted) => document
            .path
            .as_deref()
            .map_or_else(Vec::new, |path| files::suggestions(path, prefix, wanted)),
        ValueKind::Location if !prefix.contains("://") => {
            document.path.as_deref().map_or_else(Vec::new, |path| {
                files::suggestions(path, prefix, mcman_kdl::PathKind::Any)
            })
        }
        _ => Vec::new(),
    }
}

fn node_names(parent: &NodeDescription) -> Vec<Suggestion> {
    parent
        .children
        .iter()
        .map(|child| Suggestion {
            label: child.name.to_owned(),
            value: child.name.to_owned(),
            snippet: Some(node_snippet(&child.describe())),
            kind: SuggestionKind::Node,
            description: Some(child.meaning.to_owned()),
            ..Suggestion::default()
        })
        .collect()
}

fn node_snippet(node: &NodeDescription) -> String {
    let takes_values = !node.entries.is_empty() || node.accepts_any_property;

    match (takes_values, node.children.is_empty()) {
        (true, false) => format!("{} $1 {{\n\t$0\n}}", node.name),
        (false, false) => format!("{} {{\n\t$0\n}}", node.name),
        (true, true) => format!("{} $0", node.name),
        (false, true) => node.name.to_owned(),
    }
}

fn property_names(description: &NodeDescription, at: &NodeAt) -> Vec<Suggestion> {
    let is_written = |name: &str| at.find_written(|entry| entry.name == name).is_some();
    let applies = |entry: &DescribedEntry| {
        entry.only_with.is_none_or(|(condition, value)| {
            at.find_written(|written| written.name == condition.name)
                .is_some_and(|written| written.text == value)
        })
    };
    let is_replaced = |entry: &DescribedEntry| {
        let name = Some(entry.entry.name);

        entry.entry.instead_of.is_some_and(is_written)
            || at
                .find_written(|written| written.instead_of == name)
                .is_some()
    };

    description
        .entries_with(at.variant.as_deref())
        .iter()
        .filter(|entry| entry.is_property() && entry.argument_index().is_none())
        .filter(|entry| !is_written(entry.entry.name) && !is_replaced(entry) && applies(entry))
        .map(|entry| Suggestion {
            label: format!("{}=", entry.entry.name),
            value: entry.entry.name.to_owned(),
            snippet: Some(property_snippet(entry.entry.name, entry.entry.values)),
            kind: SuggestionKind::Property,
            description: Some(entry.entry.meaning_with_default()),
            ..Suggestion::default()
        })
        .collect()
}
