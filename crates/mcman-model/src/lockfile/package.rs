use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlWrite, Reader, ValueKind};

use crate::{lockfile::Locked, satisfies::Satisfies};

pub type LockedPackage = Locked<DeclaredPackage>;

const NAME: EntryDescription = EntryDescription::new(
    "package name",
    ValueKind::Text,
    "what the package is called",
);
const DECLARED: EntryDescription = EntryDescription::new(
    "declared",
    ValueKind::Text,
    "a hash of the package as it was written",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredPackage {
    pub name: String,
    pub declaration_hash: String,
}

impl KdlMaybeRead for DeclaredPackage {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        Some(Self {
            name: reader.required_argument(&NAME),
            declaration_hash: reader.required_property(&DECLARED),
        })
    }
}

impl KdlWrite for DeclaredPackage {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        node.push((DECLARED.name, self.declaration_hash.as_str()));
    }
}

impl Satisfies for DeclaredPackage {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}
