use std::fmt;

mod description;
mod errors;
mod formatting;
pub mod loose;
mod reader;
mod recover;
mod spanned;
mod unknown;
mod variants;

pub use description::{
    AllowedValue, AskEntries, ChildDescription, DescribedEntry, DomainValue, EntryDescription,
    NodeDescription, PathKind, Position, ValueKind,
};
pub use errors::{DecodeError, DecodeErrors, Errors, KdlParseError};
pub use formatting::{format, indent_unit, newline_of, FormatError};
pub use kdl::{KdlDocument, KdlNode, KdlValue};
pub use reader::{ChildNode, Reader};
pub use recover::{parse_recovering, Recovered};
pub use spanned::Spanned;
use unknown::unknown_name;

pub trait KdlRead: Sized {
    fn read(reader: &mut Reader) -> Self;

    fn read_node(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let value = Self::read(&mut reader);
        reader.reject_unread();

        value
    }

    fn read_spanned(node: &KdlNode, errors: &mut Errors) -> Spanned<Self> {
        Spanned::new(Self::read_node(node, errors), node.span())
    }

    fn read_recovering(recovered: &Recovered) -> (Self, Vec<DecodeError>) {
        let mut root = KdlNode::new("");
        root.set_children(recovered.document.clone());

        let mut errors = Errors::default();
        let value = Self::read_node(&root, &mut errors);
        let mut found = recovered.errors.clone();
        found.extend(
            errors
                .into_vec()
                .into_iter()
                .filter(|error| !recovered.is_blanked(error.at)),
        );

        (value, found)
    }

    fn parse_from_str(name: &str, text: &str) -> Result<Self, KdlParseError> {
        let document: KdlDocument = text.parse()?;
        let mut root = KdlNode::new("");
        root.set_children(document);

        let mut errors = Errors::default();
        let value = Self::read_node(&root, &mut errors);

        match errors.into_report(name, text) {
            Some(report) => Err(report.into()),
            None => Ok(value),
        }
    }
}

pub trait KdlWrite {
    fn write(&self, node: &mut KdlNode);

    fn to_kdl(&self, name: &str) -> KdlNode {
        let mut node = KdlNode::new(name);
        self.write(&mut node);

        node
    }

    fn to_kdl_str(&self) -> String {
        let mut root = KdlNode::new("");
        self.write(&mut root);

        let mut document = root.children_mut().take().unwrap_or_default();
        document.autoformat();
        document.to_string()
    }
}

pub trait KdlNamedNode {
    const NODE_NAME: &'static str;
    const MEANING: &'static str;

    fn to_named_kdl(&self) -> KdlNode
    where
        Self: KdlWrite,
    {
        self.to_kdl(Self::NODE_NAME)
    }
}

pub trait KdlVariant: KdlVariantRead + KdlWrite {
    const TYPE_NAME: &'static str;
    const MEANING: &'static str;
}

pub trait KdlVariantRead: Sized {
    fn read_variant(reader: &mut Reader) -> Option<Self>;
}

impl<T: KdlRead> KdlVariantRead for T {
    fn read_variant(reader: &mut Reader) -> Option<Self> {
        Some(T::read(reader))
    }
}

pub trait KdlMaybeRead: Sized {
    fn read_with(reader: &mut Reader) -> Option<Self>;

    fn read(node: &KdlNode, errors: &mut Errors) -> Option<Self> {
        let mut reader = Reader::new(node, errors);
        let value = Self::read_with(&mut reader)?;
        reader.reject_unread();

        Some(value)
    }

    fn read_spanned(node: &KdlNode, errors: &mut Errors) -> Option<Spanned<Self>> {
        Some(Spanned::new(Self::read(node, errors)?, node.span()))
    }
}

pub fn write_entries(value: &impl KdlWrite, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut node = KdlNode::new("");
    value.write(&mut node);

    for (index, entry) in node.entries().iter().enumerate() {
        if index > 0 {
            f.write_str(" ")?;
        }
        write!(f, "{entry}")?;
    }

    Ok(())
}

pub fn id_value(id: &str) -> KdlValue {
    match id.parse::<u64>() {
        Ok(number) if number.to_string() == id => KdlValue::Integer(number.into()),
        _ => KdlValue::String(id.to_owned()),
    }
}

pub fn push_child(node: &mut KdlNode, child: KdlNode) {
    node.ensure_children().nodes_mut().push(child);
}

pub fn push_property(
    node: &mut KdlNode,
    property: &EntryDescription,
    value: Option<impl Into<KdlValue>>,
) {
    if let Some(value) = value {
        node.push((property.name, value.into()));
    }
}

pub fn push_children<T: KdlWrite>(node: &mut KdlNode, name: &str, items: &[T]) {
    for item in items {
        push_child(node, item.to_kdl(name));
    }
}

pub fn reject_node(node: &KdlNode, errors: &mut Errors, allowed: &[&str]) {
    let name = node.name().value();
    errors.push(node.span(), unknown_name("unexpected node", name, allowed));
}
