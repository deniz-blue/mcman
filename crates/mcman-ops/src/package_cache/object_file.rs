use mcman_io::relative_path::RelativePath;
use mcman_store::StoredObject;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectFile {
    pub path: RelativePath,
    #[serde(flatten)]
    pub object: StoredObject,
    #[serde(default, skip_serializing_if = "is_false")]
    pub executable: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl ObjectFile {
    pub fn in_directory(&self, directory: &RelativePath) -> ObjectFile {
        ObjectFile {
            path: directory.join(&self.path),
            ..self.clone()
        }
    }
}
