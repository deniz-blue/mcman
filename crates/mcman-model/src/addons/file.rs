use std::path::{Path, PathBuf};

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, PathKind, Reader, ValueKind};
use serde::{Deserialize, Serialize};

use super::{filename::read_filename, source_path};

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::File),
    "File path relative to the manifest",
);
const FILENAME: EntryDescription =
    EntryDescription::new("filename", ValueKind::Text, "Output file name")
        .with_default("Same name");

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileAddon {
    pub from: PathBuf,
    pub path: RelativePath,
}

impl KdlVariant for FileAddon {
    const TYPE_NAME: &'static str = "file";
    const MEANING: &'static str = "Use a local file";
}

impl KdlRead for FileAddon {
    fn read(reader: &mut Reader) -> Self {
        let from = source_path(reader.required_argument(&SOURCE));
        let path = read_filename(reader, &FILENAME).or_else(|| file_name_of(&from));

        if path.is_none() && !from.as_os_str().is_empty() {
            reader.reject("`file` needs a `filename` when its source has no file name".to_owned());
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
            node.push((FILENAME.name, self.path.to_string()));
        }
    }
}

fn file_name_of(from: &Path) -> Option<RelativePath> {
    RelativePath::parse(from.file_name()?.to_str()?).ok()
}
