use std::collections::BTreeSet;

use mcman_kdl::{parse_recovering, DecodeError, KdlDocument, KdlRead, NodeDescription, Reader};

mod directory;
mod entry;
mod group;
mod include;
mod line;
mod meta;
mod package;
mod target;
mod write;

pub use directory::Directory;
pub use entry::EntryNodeKind;
pub use group::Group;
pub use include::{
    CurseForgeInclude, Exclude, Include, IncludedFrom, IncludedPack, MrpackInclude, PackFormat,
    PackweaveInclude, PackwizInclude,
};
pub use line::Line;
pub use meta::TargetMeta;
pub use package::{Package, PackageSelection};
pub(crate) use target::TARGET_NAME;
pub use target::{InvalidTargetName, Target, TargetName, TargetType, UnknownTargetType};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Manifest {
    pub root: Group,
}

#[derive(Clone)]
pub struct ReadManifest {
    pub syntax_error: Option<DecodeError>,
    pub document: KdlDocument,
    pub manifest: Manifest,
    pub errors: Vec<DecodeError>,
}

impl Manifest {
    pub fn describe() -> NodeDescription {
        NodeDescription::of("", "a pack or server", |reader| {
            Self::read(reader);
        })
    }

    pub fn read_text(text: &str) -> ReadManifest {
        let recovered = parse_recovering(text);
        let (manifest, errors) = Self::read_recovering(&recovered);

        ReadManifest {
            syntax_error: recovered.errors.first().cloned(),
            document: recovered.document,
            manifest,
            errors,
        }
    }
}

pub fn node_names() -> BTreeSet<&'static str> {
    Manifest::describe()
        .reachable_nodes()
        .iter()
        .map(|node| node.name)
        .collect()
}

impl KdlRead for Manifest {
    fn read(reader: &mut Reader) -> Self {
        Self {
            root: Group::read_contents(reader),
        }
    }
}
