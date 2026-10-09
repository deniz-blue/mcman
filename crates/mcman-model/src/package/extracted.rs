use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedFile {
    pub entry: RelativePath,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub executable: bool,
}

impl KdlNamedNode for ExtractedFile {
    const NODE_NAME: &'static str = "extract";
}

impl KdlRead for ExtractedFile {
    fn read(reader: &mut Reader) -> Self {
        let entry: RelativePath = reader
            .required_parsed_argument("pack entry")
            .unwrap_or_default();
        let path = reader
            .parsed_property("path")
            .unwrap_or_else(|| entry.clone());
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("an `extract` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });

        Self {
            entry,
            path,
            checksums,
            executable: reader.flag_property("executable"),
        }
    }
}

impl KdlWrite for ExtractedFile {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.entry.to_string());
        if self.path != self.entry {
            node.push(("path", self.path.to_string()));
        }
        self.checksums.write(node);
        if self.executable {
            node.push(("executable", true));
        }
    }
}
