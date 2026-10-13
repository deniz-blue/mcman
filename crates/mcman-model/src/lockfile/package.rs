use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{Errors, KdlRead, KdlWrite, Reader};

use crate::{
    addons::AddonMeta,
    lockfile::{push_directory, read_directory, DIRECTORY_NODE},
    package::{Package, PackageContents},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredPackage {
    pub name: String,
    pub declaration_hash: String,
    pub directory: RelativePath,
    pub package: Package,
}

impl DeclaredPackage {
    pub(super) fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let name = reader.required_argument("package name");
        let declaration_hash = reader.required_property("declared");
        let meta = AddonMeta::read(&mut reader);
        let children = reader.children();
        reader.reject_unread();

        let (directories, body): (Vec<&KdlNode>, Vec<&KdlNode>) = children
            .iter()
            .partition(|child| child.name().value() == DIRECTORY_NODE);
        let directory = directories
            .into_iter()
            .map(|child| read_directory(child, errors))
            .last()
            .unwrap_or_default();

        Self {
            name,
            declaration_hash,
            directory,
            package: Package {
                contents: PackageContents::read_children(&body, errors),
                meta,
            },
        }
    }
}

impl KdlWrite for DeclaredPackage {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        node.push(("declared", self.declaration_hash.as_str()));

        push_directory(node, &self.directory);

        self.package.write(node);
    }
}
