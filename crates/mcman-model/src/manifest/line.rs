use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlNamedNode, KdlNode};

use crate::{
    addons::{Addon, AddonMeta},
    manifest::{group::line_of, Directory, Group, Include, Package, Target, TargetMeta},
    platform::Platform,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Group(Option<String>),
    Directory { path: RelativePath, meta: AddonMeta },
    Package(Package),
    Use(Addon),
    Include(Include),
    Platform(Platform),
    Target(Target),
    Meta(TargetMeta),
}

impl Line {
    pub fn read(node: &KdlNode) -> Option<Self> {
        line_of(node)
    }

    pub fn node_name(&self) -> &'static str {
        match self {
            Self::Group(_) => Group::NODE_NAME,
            Self::Directory { .. } => Directory::NODE_NAME,
            Self::Package(_) => Package::NODE_NAME,
            Self::Use(_) => Addon::NODE_NAME,
            Self::Include(_) => Include::NODE_NAME,
            Self::Platform(_) => Platform::NODE_NAME,
            Self::Target(_) => Target::NODE_NAME,
            Self::Meta(_) => TargetMeta::NODE_NAME,
        }
    }
}
