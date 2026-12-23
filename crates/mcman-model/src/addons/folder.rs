use std::path::PathBuf;

use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, PathKind, Reader, ValueKind};

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::Folder),
    "the folder's path, from the folder mcman.kdl is in",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderAddon {
    pub from: PathBuf,
}

impl KdlVariant for FolderAddon {
    const TYPE_NAME: &'static str = "folder";
    const MEANING: &'static str = "what is inside a folder of your own";
}

impl KdlRead for FolderAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: path_clean::clean(reader.required_argument(&SOURCE)),
        }
    }
}

impl KdlWrite for FolderAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
    }
}
