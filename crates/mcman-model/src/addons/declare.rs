macro_rules! addon_source {
    (
        $(#[$attribute:meta])*
        $name:ident($type_name:literal, $meaning:literal) {
            $($(#[$field_attribute:meta])* $field:ident: $type:ty = $read:ident($($entry:ident)?)),+ $(,)?
        }
    ) => {
        #[serde_with::skip_serializing_none]
        $(#[$attribute])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub struct $name {
            $($(#[$field_attribute])* pub $field: $type,)+
        }

        impl mcman_kdl::KdlVariant for $name {
            const TYPE_NAME: &'static str = $type_name;
            const MEANING: &'static str = $meaning;
        }

        impl mcman_kdl::KdlRead for $name {
            fn read(reader: &mut mcman_kdl::Reader) -> Self {
                Self {
                    $($field: read_field!($read, reader $(, $entry)?),)+
                }
            }
        }

        impl mcman_kdl::KdlWrite for $name {
            fn write(&self, node: &mut mcman_kdl::KdlNode) {
                $(write_field!($read, node, self.$field $(, $entry)?);)+
            }
        }
    };
}

macro_rules! read_field {
    (install, $reader:ident) => {
        InstallKind::read($reader, <Self as mcman_kdl::KdlVariant>::TYPE_NAME)
    };
    (default_argument, $reader:ident, $entry:ident) => {
        $reader.parsed_argument(&$entry).unwrap_or_default()
    };
    (default_property, $reader:ident, $entry:ident) => {
        $reader.parsed_property(&$entry).unwrap_or_default()
    };
    (required_path, $reader:ident, $entry:ident) => {
        $crate::addons::source_path($reader.required_argument(&$entry))
    };
    ($method:ident, $reader:ident, $entry:ident) => {
        $reader.$method(&$entry)
    };
}

macro_rules! write_field {
    (install, $node:ident, $value:expr) => {
        $node.push($value.name())
    };
    (required_argument, $node:ident, $value:expr, $entry:ident) => {
        $node.push($value.as_str())
    };
    (required_argument_or_property, $node:ident, $value:expr, $entry:ident) => {
        $node.push($value.as_str())
    };
    (required_id_argument_or_property, $node:ident, $value:expr, $entry:ident) => {
        $node.push(mcman_kdl::id_value(&$value))
    };
    (required_property, $node:ident, $value:expr, $entry:ident) => {
        $node.push(($entry.name, $value.as_str()))
    };
    (required_path, $node:ident, $value:expr, $entry:ident) => {
        $node.push($value.to_string_lossy().as_ref())
    };
    (property, $node:ident, $value:expr, $entry:ident) => {
        mcman_kdl::push_property($node, &$entry, $value.as_deref())
    };
    (id_property, $node:ident, $value:expr, $entry:ident) => {
        mcman_kdl::push_property($node, &$entry, $value.as_deref())
    };
    (parsed_property, $node:ident, $value:expr, $entry:ident) => {
        mcman_kdl::push_property($node, &$entry, $value.map(|value| value.to_string()))
    };
    (list_property, $node:ident, $value:expr, $entry:ident) => {
        if !$value.is_empty() {
            $node.push(($entry.name, $value.join(" ")));
        }
    };
    (default_argument, $node:ident, $value:expr, $entry:ident) => {
        if $value != Default::default() {
            $node.push($value.to_string());
        }
    };
    (default_property, $node:ident, $value:expr, $entry:ident) => {
        let written = ($value != Default::default()).then(|| $value.to_string());
        mcman_kdl::push_property($node, &$entry, written)
    };
}
