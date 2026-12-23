use std::collections::BTreeSet;

use mcman_kdl::{KdlRead, NodeDescription, Reader};

mod directory;
mod entry;
mod group;
mod include;
mod meta;
mod package;
mod target;

pub use directory::Directory;
pub use entry::EntryKind;
pub use group::Group;
pub use include::{Include, IncludeKind, MrpackInclude, PackweaveInclude, PackwizInclude};
pub use meta::TargetMeta;
pub use package::{Package, PackageSelection};
pub(crate) use target::TARGET_NAME;
pub use target::{InvalidTargetName, Target, TargetName, TargetType, UnknownTargetType};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Manifest {
    pub root: Group,
}

impl Manifest {
    pub fn describe() -> NodeDescription {
        NodeDescription::of("", "a pack or server", |reader| {
            Self::read(reader);
        })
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
