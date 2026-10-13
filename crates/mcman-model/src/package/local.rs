use std::path::PathBuf;

use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile {
    pub from: PathBuf,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub executable: bool,
}

impl KdlNamedNode for LocalFile {
    const NODE_NAME: &'static str = "file";
}

impl KdlRead for LocalFile {
    fn read(reader: &mut Reader) -> Self {
        let from = PathBuf::from(reader.required_argument("source path"));
        let path = reader.required_parsed_property("path").unwrap_or_default();
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `file` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });

        Self {
            from,
            path,
            checksums,
            executable: reader.flag_property("executable"),
        }
    }
}

impl KdlWrite for LocalFile {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
        node.push(("path", self.path.to_string()));
        self.checksums.write(node);
        if self.executable {
            node.push(("executable", true));
        }
    }
}
