use mcman_io::relative_path::RelativePath;
use mcman_kdl::KdlNode;

use crate::{
    addons::{Addon, AddonMeta},
    manifest::{group::line_of, Include, Package, Target, TargetMeta},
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
}
