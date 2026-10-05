use std::fmt::Display;

use kdl::KdlNode;

use crate::core::{
    checksum::Checksums,
    kdl::{kdl_variants, write_entries, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader},
    location::Location,
};

kdl_variants! {
    Include reads "pack format" writes "include" {
        Mrpack => MrpackInclude,
        Packwiz => PackwizInclude,
    }
}

impl Include {
    pub fn name(&self) -> String {
        match self {
            Self::Mrpack(include) => include.location.to_string(),
            Self::Packwiz(include) => include.location.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MrpackInclude {
    pub location: Location,
    pub checksums: Option<Checksums>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackwizInclude {
    pub location: Location,
    pub checksums: Option<Checksums>,
}

impl KdlVariant for MrpackInclude {
    const TYPE_NAME: &'static str = "mrpack";
}

impl KdlRead for MrpackInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument("pack location")),
            checksums: Checksums::read_with(reader),
        }
    }
}

impl KdlWrite for MrpackInclude {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.location.to_string());
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
    }
}

impl KdlVariant for PackwizInclude {
    const TYPE_NAME: &'static str = "packwiz";
}

impl KdlRead for PackwizInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument("pack location")),
            checksums: Checksums::read_with(reader),
        }
    }
}

impl KdlWrite for PackwizInclude {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.location.to_string());
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
    }
}
