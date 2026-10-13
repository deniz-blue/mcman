use kdl::KdlNode;
use mcman_kdl::{KdlMaybeRead, KdlWrite, Reader};

use crate::{lockfile::Locked, satisfies::Satisfies};

pub type LockedPackage = Locked<DeclaredPackage>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredPackage {
    pub name: String,
    pub declaration_hash: String,
}

impl KdlMaybeRead for DeclaredPackage {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        Some(Self {
            name: reader.required_argument("package name"),
            declaration_hash: reader.required_property("declared"),
        })
    }
}

impl KdlWrite for DeclaredPackage {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        node.push(("declared", self.declaration_hash.as_str()));
    }
}

impl Satisfies for DeclaredPackage {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}
