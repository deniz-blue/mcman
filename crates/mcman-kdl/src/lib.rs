use std::fmt;

use kdl::KdlDocument;

mod errors;
mod reader;
mod spanned;

pub use errors::{DecodeError, DecodeErrors, Errors, KdlParseError};
pub use kdl::KdlNode;
pub use reader::Reader;
pub use spanned::Spanned;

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

    fn to_named_kdl(&self) -> KdlNode
    where
        Self: KdlWrite,
    {
        self.to_kdl(Self::NODE_NAME)
    }
}

pub trait KdlVariant: KdlRead + KdlWrite {
    const TYPE_NAME: &'static str;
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

pub fn push_child(node: &mut KdlNode, child: KdlNode) {
    node.ensure_children().nodes_mut().push(child);
}

pub fn push_children<T: KdlWrite>(node: &mut KdlNode, name: &str, items: &[T]) {
    for item in items {
        push_child(node, item.to_kdl(name));
    }
}

pub fn reject_node(node: &KdlNode, errors: &mut Errors, allowed: &[&str]) {
    let name = node.name().value();
    errors.push(
        node.span(),
        format!(
            "unexpected node `{name}`, expected one of: {}",
            allowed.join(", ")
        ),
    );
}

#[macro_export]
macro_rules! kdl_variants {
    (
        $enum:ident reads $label:literal {
            $($variant:ident => $type:path),* $(,)?
        }
    ) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum $enum {
            $($variant($type),)*
        }

        impl $enum {
            const TYPE_NAMES: &[&str] = &[$(<$type as $crate::KdlVariant>::TYPE_NAME,)*];

            pub fn type_name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => <$type as $crate::KdlVariant>::TYPE_NAME,)*
                }
            }
        }

        $(
            impl From<$type> for $enum {
                fn from(value: $type) -> Self {
                    Self::$variant(value)
                }
            }
        )*

        impl $crate::KdlWrite for $enum {
            fn write(&self, node: &mut $crate::KdlNode) {
                node.push(self.type_name());

                match self {
                    $(Self::$variant(value) => $crate::KdlWrite::write(value, node),)*
                }
            }
        }

        impl $crate::KdlMaybeRead for $enum {
            fn read_with(reader: &mut $crate::Reader) -> Option<Self> {
                let type_name = reader.required_argument($label);

                match type_name.as_str() {
                    $(<$type as $crate::KdlVariant>::TYPE_NAME => {
                        Some(Self::$variant($crate::KdlRead::read(reader)))
                    })*
                    _ => {
                        reader.unknown_type($label, &type_name, Self::TYPE_NAMES);
                        None
                    }
                }
            }
        }

        impl ::std::fmt::Display for $enum {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                $crate::write_entries(self, f)
            }
        }
    };
}
