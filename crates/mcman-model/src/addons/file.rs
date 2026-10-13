use std::path::{Path, PathBuf};

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlRead, KdlVariant, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileAddon {
    pub from: PathBuf,
    pub path: RelativePath,
}

impl KdlVariant for FileAddon {
    const TYPE_NAME: &'static str = "file";
}

impl KdlRead for FileAddon {
    fn read(reader: &mut Reader) -> Self {
        let from: PathBuf = path_clean::clean(reader.required_argument("source path"));
        let path = reader
            .parsed_property("path")
            .or_else(|| file_name_of(&from));

        if path.is_none() {
            reader.reject("`file` needs a `path` when its source has no file name".to_owned());
        }

        Self {
            from,
            path: path.unwrap_or_default(),
        }
    }
}

impl KdlWrite for FileAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
        if file_name_of(&self.from).as_ref() != Some(&self.path) {
            node.push(("path", self.path.to_string()));
        }
    }
}

fn file_name_of(from: &Path) -> Option<RelativePath> {
    RelativePath::parse(from.file_name()?.to_str()?).ok()
}
