#[macro_export]
macro_rules! kdl_variants {
    (
        $(#[$attribute:meta])*
        $enum:ident($kind:ident) reads $selector:ident {
            $($variant:ident => $type:path),* $(,)?
        }
    ) => {
        $(#[$attribute])*
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum $enum {
            $($variant($type),)*
        }

        #[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
        pub enum $kind {
            $($variant,)*
        }

        impl $kind {
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            pub const fn type_name(self) -> &'static str {
                match self {
                    $(Self::$variant => <$type as $crate::KdlVariant>::TYPE_NAME,)*
                }
            }

            pub const fn meaning(self) -> &'static str {
                match self {
                    $(Self::$variant => <$type as $crate::KdlVariant>::MEANING,)*
                }
            }
        }

        impl $enum {
            const TYPE_NAMES: &[&str] = &[$(<$type as $crate::KdlVariant>::TYPE_NAME,)*];

            pub fn kind(&self) -> $kind {
                match self {
                    $(Self::$variant(_) => $kind::$variant,)*
                }
            }

            pub fn type_name(&self) -> &'static str {
                self.kind().type_name()
            }

            pub fn describe_variants() -> Vec<$crate::NodeDescription> {
                vec![$($crate::NodeDescription::of(
                    <$type as $crate::KdlVariant>::TYPE_NAME,
                    <$type as $crate::KdlVariant>::MEANING,
                    |reader| {
                        <$type as $crate::KdlVariantRead>::read_variant(reader);
                    },
                ),)*]
            }
        }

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
                reader.variants(Self::describe_variants);
                let type_name = reader.required_argument(&$selector);

                match type_name.as_str() {
                    $(<$type as $crate::KdlVariant>::TYPE_NAME => {
                        $crate::KdlVariantRead::read_variant(reader).map(Self::$variant)
                    })*
                    _ => {
                        reader.unknown_type($selector.name, &type_name, Self::TYPE_NAMES);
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
