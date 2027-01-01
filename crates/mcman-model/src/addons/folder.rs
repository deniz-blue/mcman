use std::path::PathBuf;

use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, PathKind, Reader, ValueKind};

use super::source_path;
use crate::satisfies::Satisfies;

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::Folder),
    "Folder path relative to the manifest",
);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FolderAddon {
    pub from: PathBuf,
}

impl KdlVariant for FolderAddon {
    const TYPE_NAME: &'static str = "folder";
    const MEANING: &'static str = "Use files from a local folder";
}

impl KdlRead for FolderAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: source_path(reader.required_argument(&SOURCE)),
        }
    }
}

impl Satisfies for FolderAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}

impl KdlWrite for FolderAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
    }
}
