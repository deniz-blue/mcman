use kdl::KdlNode;
use mcman_io::{checksum::Checksums, location::Location};
use mcman_kdl::{kdl_variants, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader};

use crate::manifest::EntryKind;

kdl_variants! {
    Include reads "pack format" {
        Mrpack => MrpackInclude,
        Packwiz => PackwizInclude,
        Packweave => PackweaveInclude,
    }
}

impl Include {
    pub fn location(&self) -> &Location {
        match self {
            Self::Mrpack(include) => &include.location,
            Self::Packwiz(include) => &include.location,
            Self::Packweave(include) => &include.location,
        }
    }

    pub fn checksums(&self) -> Option<&Checksums> {
        match self {
            Self::Mrpack(include) => include.checksums.as_ref(),
            Self::Packwiz(include) => include.checksums.as_ref(),
            Self::Packweave(include) => include.checksums.as_ref(),
        }
    }

    pub fn label(&self) -> String {
        let location = self.location().clone();
        let unpinned = match self {
            Self::Mrpack(_) => Self::Mrpack(MrpackInclude {
                location,
                checksums: None,
            }),
            Self::Packwiz(_) => Self::Packwiz(PackwizInclude {
                location,
                checksums: None,
            }),
            Self::Packweave(_) => Self::Packweave(PackweaveInclude {
                location,
                checksums: None,
            }),
        };

        EntryKind::Include.label(&unpinned)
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackweaveInclude {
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

impl KdlVariant for PackweaveInclude {
    const TYPE_NAME: &'static str = "packweave";
}

impl KdlRead for PackweaveInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument("pack location")),
            checksums: Checksums::read_with(reader),
        }
    }
}

impl KdlWrite for PackweaveInclude {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.location.to_string());
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
    }
}
