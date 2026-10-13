use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_children, reject_node, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader,
};

use crate::{
    addons::AddonSource,
    lockfile::{push_directory, read_directory, DIRECTORY_NODE},
    manifest::Include,
    package::Package,
};

const LOCKED_NODES: &[&str] = &[DIRECTORY_NODE, Package::NODE_NAME];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked<D> {
    pub resolved: D,
    pub directory: RelativePath,
    pub packages: Vec<Package>,
}

pub type LockedAddon = Locked<AddonSource>;
pub type LockedInclude = Locked<Include>;

impl<D: KdlMaybeRead> KdlMaybeRead for Locked<D> {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let resolved = D::read_with(reader)?;
        let children = reader.children();
        let errors = reader.errors();

        let mut directory = RelativePath::root();
        let mut packages = Vec::new();

        for child in children {
            match child.name().value() {
                DIRECTORY_NODE => directory = read_directory(child, errors),
                Package::NODE_NAME => packages.push(Package::read_node(child, errors)),
                _ => reject_node(child, errors, LOCKED_NODES),
            }
        }

        Some(Self {
            resolved,
            directory,
            packages,
        })
    }
}

impl<D: KdlWrite> KdlWrite for Locked<D> {
    fn write(&self, node: &mut KdlNode) {
        self.resolved.write(node);

        push_directory(node, &self.directory);

        push_children(node, Package::NODE_NAME, &self.packages);
    }
}
