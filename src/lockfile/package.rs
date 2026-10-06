use kdl::KdlNode;

use crate::{
    core::{
        kdl::{Errors, KdlWrite, Reader},
        relative_path::RelativePath,
    },
    lockfile::{push_directory, read_directory, DIRECTORY_NODE},
    package::Package,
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
            package: Package::read_children(&body, errors),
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
