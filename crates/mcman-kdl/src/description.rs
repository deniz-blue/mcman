use std::{any::Any, collections::VecDeque, fmt::Debug};

use kdl::KdlNode;

use crate::{Errors, Reader};

pub trait DomainValue: Any + Debug + Send + Sync {}

impl<T: Any + Debug + Send + Sync> DomainValue for T {}

#[derive(Debug)]
pub struct EntryDescription {
    pub name: &'static str,
    pub values: ValueKind,
    pub meaning: &'static str,
    pub default: Option<&'static str>,
    pub instead_of: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum ValueKind {
    Text,
    Number,
    Boolean,
    OneOf(&'static [AllowedValue]),
    Variant,
    Path(PathKind),
    Location,
    Url,
    Domain(&'static dyn DomainValue),
}

impl ValueKind {
    pub fn domain<T: Any>(&self) -> Option<&'static T> {
        match *self {
            Self::Domain(value) => (value as &'static dyn Any).downcast_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    File,
    Folder,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllowedValue {
    pub name: &'static str,
    pub meaning: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Argument(usize),
    Property,
    ArgumentOrProperty(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct DescribedEntry {
    pub entry: &'static EntryDescription,
    pub position: Position,
    pub required: bool,
    pub only_with: Option<(&'static EntryDescription, &'static str)>,
}

pub type AskEntries = fn(&mut Reader<'_, '_>);

#[derive(Clone, Debug)]
pub struct ChildDescription {
    pub name: &'static str,
    pub meaning: &'static str,
    pub ask: AskEntries,
}

#[derive(Debug, Default)]
pub struct NodeDescription {
    pub name: &'static str,
    pub meaning: &'static str,
    pub entries: Vec<DescribedEntry>,
    pub accepts_any_property: bool,
    pub reads_raw_children: bool,
    pub variants: Vec<NodeDescription>,
    pub children: Vec<ChildDescription>,
}

impl EntryDescription {
    pub const fn new(name: &'static str, values: ValueKind, meaning: &'static str) -> Self {
        Self {
            name,
            values,
            meaning,
            default: None,
            instead_of: None,
        }
    }

    pub const fn instead_of(mut self, other: &'static str) -> Self {
        self.instead_of = Some(other);
        self
    }

    pub const fn with_default(mut self, default: &'static str) -> Self {
        self.default = Some(default);
        self
    }

    pub fn meaning_with_default(&self) -> String {
        match self.default {
            Some(default) => format!("{} (default: {default})", self.meaning),
            None => self.meaning.to_owned(),
        }
    }
}

impl AllowedValue {
    pub const fn new(name: &'static str, meaning: &'static str) -> Self {
        Self { name, meaning }
    }
}

impl DescribedEntry {
    pub fn argument_index(&self) -> Option<usize> {
        match self.position {
            Position::Argument(index) | Position::ArgumentOrProperty(index) => Some(index),
            Position::Property => None,
        }
    }

    pub fn is_property(&self) -> bool {
        !matches!(self.position, Position::Argument(_))
    }

    fn after_arguments(mut self, count: usize) -> Self {
        self.position = match self.position {
            Position::Argument(index) => Position::Argument(index + count),
            Position::ArgumentOrProperty(index) => Position::ArgumentOrProperty(index + count),
            Position::Property => Position::Property,
        };
        self
    }
}

impl NodeDescription {
    pub fn of(name: &'static str, meaning: &'static str, ask: AskEntries) -> Self {
        let node = KdlNode::new(name);
        let mut errors = Errors::default();
        let mut reader = Reader::describing(&node, &mut errors);
        ask(&mut reader);

        Self {
            name,
            meaning,
            ..reader.into_description()
        }
    }

    pub fn child(&self, name: &str) -> Option<NodeDescription> {
        let child = self.children.iter().find(|child| child.name == name)?;

        Some(child.describe())
    }

    pub fn reachable_nodes(&self) -> Vec<NodeDescription> {
        let mut found: Vec<NodeDescription> = Vec::new();
        let mut unvisited: VecDeque<ChildDescription> = self.children.iter().cloned().collect();

        while let Some(child) = unvisited.pop_front() {
            let is_known = found
                .iter()
                .any(|node| node.name == child.name && node.meaning == child.meaning);

            if !is_known {
                let node = child.describe();
                unvisited.extend(node.children.iter().cloned());
                found.push(node);
            }
        }

        found
    }

    pub fn variant(&self, name: &str) -> Option<&NodeDescription> {
        self.variants.iter().find(|variant| variant.name == name)
    }

    pub fn as_variant(mut self, name: Option<&str>) -> Self {
        let added = name
            .and_then(|name| self.variant(name))
            .map(|variant| variant.children.clone())
            .unwrap_or_default();
        self.children.extend(added);

        self
    }

    pub fn entries_with(&self, variant: Option<&str>) -> Vec<DescribedEntry> {
        let selectors = self
            .entries
            .iter()
            .filter(|entry| entry.argument_index().is_some())
            .count();
        let of_variant = variant
            .and_then(|name| self.variant(name))
            .into_iter()
            .flat_map(|variant| &variant.entries)
            .map(|entry| entry.after_arguments(selectors));

        self.entries.iter().copied().chain(of_variant).collect()
    }
}

impl ChildDescription {
    pub fn describe(&self) -> NodeDescription {
        NodeDescription::of(self.name, self.meaning, self.ask)
    }
}
