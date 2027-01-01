macro_rules! addon_source {
    (
        $(#[$attribute:meta])*
        $name:ident($type_name:literal, $meaning:literal) {
            $($field:ident: $type:ty = $read:ident($($entry:ident)?) => $reuse:ident),+ $(,)?
        }
    ) => {
        $(#[$attribute])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name {
            $(pub $field: $type,)+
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

        impl $crate::satisfies::Satisfies for $name {
            fn satisfies(&self, request: &Self) -> bool {
                true $(&& field_satisfies!($reuse, self.$field, request.$field))+
            }
        }
    };
}

macro_rules! field_satisfies {
    (same, $locked:expr, $written:expr) => {
        $locked == $written
    };
    (exact, $locked:expr, $written:expr) => {
        $crate::satisfies::is_none_or_eq(
            $crate::satisfies::exact_version($written.as_deref()),
            $locked.as_deref(),
        )
    };
    (glob, $locked:expr, $written:expr) => {
        $crate::satisfies::is_none_or_match($written.as_deref(), $locked.as_deref())
    };
    (any, $locked:expr, $written:expr) => {
        true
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
        if $value != Default::default() {
            $node.push(($entry.name, $value.to_string()));
        }
    };
}
