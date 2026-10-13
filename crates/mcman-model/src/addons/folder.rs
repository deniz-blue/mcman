use std::path::PathBuf;

use kdl::KdlNode;
use mcman_kdl::{KdlRead, KdlVariant, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderAddon {
    pub from: PathBuf,
}

impl KdlVariant for FolderAddon {
    const TYPE_NAME: &'static str = "folder";
}

impl KdlRead for FolderAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: path_clean::clean(reader.required_argument("source path")),
        }
    }
}

impl KdlWrite for FolderAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
    }
}
