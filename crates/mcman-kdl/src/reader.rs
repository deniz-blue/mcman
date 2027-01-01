use std::{fmt::Display, str::FromStr};

use kdl::{KdlDocument, KdlEntry, KdlNode, KdlValue};
use miette::SourceSpan;

use crate::{
    unknown::{closest, unknown_name},
    EntryDescription, Errors,
};

mod arguments;
mod children;
mod describing;
mod old_spelling;
mod properties;

pub use children::ChildNode;
use describing::Asked;
use old_spelling::OldSpelling;

pub struct Reader<'a, 'e> {
    node: &'a KdlNode,
    errors: &'e mut Errors,
    arguments_read: usize,
    properties_read: Vec<&'a str>,
    children_read: bool,
    only_children: Option<&'static [&'static str]>,
    describing: bool,
    asked: Asked,
    unmet: Option<(&'static EntryDescription, &'static str)>,
    old: OldSpelling,
}

impl<'a, 'e> Reader<'a, 'e> {
    pub fn new(node: &'a KdlNode, errors: &'e mut Errors) -> Self {
        Self {
            node,
            errors,
            arguments_read: 0,
            properties_read: Vec::new(),
            children_read: false,
            only_children: None,
            describing: false,
            asked: Asked::default(),
            unmet: None,
            old: OldSpelling::default(),
        }
    }

    pub fn errors(&mut self) -> &mut Errors {
        self.errors
    }

    pub fn span(&self) -> SourceSpan {
        self.node.span()
    }

    pub fn skip_children_except(&mut self, names: &'static [&'static str]) {
        self.only_children = Some(names);
    }

    pub fn unknown_type(&mut self, label: &str, found: &str, expected: &[&str]) {
        self.reject(unknown_name(&format!("unknown {label}"), found, expected));
    }

    pub fn reject(&mut self, message: String) {
        let span = self.node.span();
        self.errors.push(span, message);
    }

    pub fn children(&mut self) -> &'a [KdlNode] {
        self.children_read = true;
        self.note_raw_children();
        child_nodes(self.node)
    }

    pub fn required_children(&mut self, message: &str) -> bool {
        self.children_read = true;

        if self.node.children().is_some() {
            return true;
        }

        let span = self.node.span();
        self.errors.push(span, message);
        false
    }

    pub fn required_child(&mut self, name: &str) -> Option<&'a KdlNode> {
        let mut matching = child_nodes(self.node)
            .iter()
            .filter(|child| child.name().value() == name);
        let first = matching.next();

        for extra in matching {
            self.errors
                .push(extra.span(), format!("only one `{name}` is allowed here"));
        }

        if first.is_none() {
            self.errors
                .push(self.node.span(), format!("missing a `{name}` child"));
        }

        first
    }

    pub fn reject_unread(self) {
        let Self {
            node,
            errors,
            arguments_read,
            properties_read,
            children_read,
            only_children: _,
            describing: _,
            asked: _,
            unmet: _,
            old,
        } = self;
        let mut arguments_seen = 0;
        let mut property_seen = false;

        if !children_read {
            if let Some(children) = node.children() {
                errors.push(
                    children.span(),
                    format!("`{}` takes no children", node.name().value()),
                );
            }
        }

        for entry in node.entries() {
            if let Some(name) = entry.name() {
                property_seen = true;
                if !properties_read.contains(&name.value()) && !old.claims(name.value()) {
                    let read = properties_read.iter().copied();
                    let meant = closest(name.value(), read)
                        .map_or_else(String::new, |close| format!(", did you mean `{close}`?"));
                    errors.push(
                        entry.span(),
                        format!("unexpected property `{}`{meant}", name.value()),
                    );
                }
            } else {
                arguments_seen += 1;
                if property_seen {
                    errors.push(entry.span(), "arguments must come before properties");
                } else if arguments_seen > arguments_read {
                    errors.push(entry.span(), "unexpected argument");
                }
            }
        }

        if let Some(rejection) = old.rejection() {
            errors.push(node.span(), rejection);
        }
    }

    fn parse<T: FromStr>(&mut self, entry: &KdlEntry) -> Option<T>
    where
        T::Err: Display,
    {
        match self.string(entry)?.parse() {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                self.errors.push(entry.span(), error.to_string());
                None
            }
        }
    }

    fn id(&mut self, entry: &KdlEntry) -> Option<String> {
        match entry.value() {
            KdlValue::Integer(number) if *number >= 0 => Some(number.to_string()),
            _ => self.string(entry),
        }
    }

    fn string(&mut self, entry: &KdlEntry) -> Option<String> {
        match entry.value() {
            KdlValue::String(value) => Some(value.clone()),
            other => {
                self.errors
                    .push(entry.span(), format!("expected a string, found {other}"));
                None
            }
        }
    }
}

fn child_nodes(node: &KdlNode) -> &[KdlNode] {
    node.children().map(KdlDocument::nodes).unwrap_or_default()
}
