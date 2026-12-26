use kdl::KdlNode;

use crate::{
    ChildDescription, DescribedEntry, EntryDescription, Errors, NodeDescription, Position, Reader,
};

#[derive(Default)]
pub(super) struct Asked {
    node: NodeDescription,
    arguments: usize,
    condition: Option<(&'static EntryDescription, &'static str)>,
}

#[derive(Clone, Copy)]
pub(super) enum Ask {
    Argument,
    Property,
    ArgumentOrProperty,
}

impl<'a, 'e> Reader<'a, 'e> {
    pub(crate) fn describing(node: &'a KdlNode, errors: &'e mut Errors) -> Self {
        Self {
            describing: true,
            ..Self::new(node, errors)
        }
    }

    pub(crate) fn into_description(self) -> NodeDescription {
        self.asked.node
    }

    pub fn asked(&self) -> &NodeDescription {
        &self.asked.node
    }

    pub(super) fn note(&mut self, entry: &'static EntryDescription, ask: Ask, required: bool) {
        let asked = &mut self.asked;
        let position = match ask {
            Ask::Argument => Position::Argument(asked.arguments),
            Ask::Property => Position::Property,
            Ask::ArgumentOrProperty => Position::ArgumentOrProperty(asked.arguments),
        };

        if !matches!(ask, Ask::Property) {
            asked.arguments += 1;
        }

        asked.node.entries.push(DescribedEntry {
            entry,
            position,
            required,
            only_with: asked.condition,
        });
    }

    pub fn only_with<T>(
        &mut self,
        entry: &'static EntryDescription,
        value: &'static str,
        applies: bool,
        read: impl FnOnce(&mut Self) -> T,
    ) -> Option<T> {
        if !applies && !self.describing {
            self.unmet = Some((entry, value));
            read(self);
            self.unmet = None;

            return None;
        }

        self.asked.condition = Some((entry, value));
        let found = read(self);
        self.asked.condition = None;

        Some(found)
    }

    pub fn variants(&mut self, describe: impl FnOnce() -> Vec<NodeDescription>) {
        if self.describing {
            self.asked.node.variants = describe();
        }
    }

    pub(super) fn note_children(&mut self, children: impl Iterator<Item = ChildDescription>) {
        if self.describing {
            self.asked.node.children.extend(children);
        }
    }

    pub(super) fn note_raw_children(&mut self) {
        self.asked.node.reads_raw_children = true;
    }

    pub(super) fn note_any_property(&mut self) {
        self.asked.node.accepts_any_property = true;
    }
}
