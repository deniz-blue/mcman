use kdl::KdlNode;

use crate::{
    core::{
        kdl::{KdlNamedNode, KdlRead, KdlWrite, Reader},
        relative_path::RelativePath,
    },
    store::ObjectKey,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct StoredObject {
    pub key: ObjectKey,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ObjectFile {
    pub path: RelativePath,
    pub object: StoredObject,
    pub executable: bool,
}

impl ObjectFile {
    pub fn in_directory(&self, directory: &RelativePath) -> ObjectFile {
        ObjectFile {
            path: directory.join(&self.path),
            ..self.clone()
        }
    }
}

impl KdlNamedNode for ObjectFile {
    const NODE_NAME: &'static str = "object";
}

impl KdlRead for ObjectFile {
    fn read(reader: &mut Reader) -> Self {
        Self {
            path: reader
                .required_parsed_argument("file path")
                .unwrap_or_default(),
            object: StoredObject {
                key: reader.required_parsed_property("key").unwrap_or_default(),
                size: reader.unsigned_property("size").unwrap_or_default(),
            },
            executable: reader.flag_property("executable"),
        }
    }
}

impl KdlWrite for ObjectFile {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.path.to_string());
        node.push(("key", self.object.key.to_hex()));
        node.push(("size", i128::from(self.object.size)));

        if self.executable {
            node.push(("executable", true));
        }
    }
}
