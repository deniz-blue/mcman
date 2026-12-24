use kdl::KdlNode;
use mcman_io::{checksum::Checksums, location::Location};
use mcman_kdl::{
    kdl_variants, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, KdlVariant, KdlWrite,
    Reader, ValueKind,
};

use crate::manifest::EntryKind;

const PACK_FORMAT: EntryDescription =
    EntryDescription::new("pack format", ValueKind::Variant, "the format of the pack");
const LOCATION: EntryDescription =
    EntryDescription::new("pack location", ValueKind::Location, "Modpack path or URL");

kdl_variants! {
    Include(IncludeKind) reads PACK_FORMAT {
        Mrpack => MrpackInclude,
        CurseForge => CurseForgeInclude,
        Packwiz => PackwizInclude,
        Packweave => PackweaveInclude,
    }
}

impl KdlNamedNode for Include {
    const NODE_NAME: &'static str = "include";
    const MEANING: &'static str = "Include a modpack";
}

impl Include {
    pub fn location(&self) -> &Location {
        match self {
            Self::Mrpack(include) => &include.location,
            Self::CurseForge(include) => &include.location,
            Self::Packwiz(include) => &include.location,
            Self::Packweave(include) => &include.location,
        }
    }

    pub fn checksums(&self) -> Option<&Checksums> {
        match self {
            Self::Mrpack(include) => include.checksums.as_ref(),
            Self::CurseForge(include) => include.checksums.as_ref(),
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
            Self::CurseForge(_) => Self::CurseForge(CurseForgeInclude {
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
pub struct CurseForgeInclude {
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
    const MEANING: &'static str = "Modrinth modpack (mrpack)";
}

impl KdlRead for MrpackInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument(&LOCATION)),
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

impl KdlVariant for CurseForgeInclude {
    const TYPE_NAME: &'static str = "curseforge";
    const MEANING: &'static str = "CurseForge modpack";
}

impl KdlRead for CurseForgeInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument(&LOCATION)),
            checksums: Checksums::read_with(reader),
        }
    }
}

impl KdlWrite for CurseForgeInclude {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.location.to_string());
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
    }
}

impl KdlVariant for PackwizInclude {
    const TYPE_NAME: &'static str = "packwiz";
    const MEANING: &'static str = "packwiz modpack";
}

impl KdlRead for PackwizInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument(&LOCATION)),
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
    const MEANING: &'static str = "packweave modpack";
}

impl KdlRead for PackweaveInclude {
    fn read(reader: &mut Reader) -> Self {
        Self {
            location: Location::from(reader.required_argument(&LOCATION)),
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
