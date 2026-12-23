use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
};
use mcman_kdl::{
    EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind,
};

const LOCATION: EntryDescription = EntryDescription::new(
    "archive location",
    ValueKind::Location,
    "where the archive is",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    pub location: Location,
    pub checksums: Checksums,
}

impl KdlNamedNode for Archive {
    const NODE_NAME: &'static str = "archive";
    const MEANING: &'static str = "an archive to unpack";
}

impl KdlRead for Archive {
    fn read(reader: &mut Reader) -> Self {
        let location = Location::from(reader.required_argument(&LOCATION));
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `archive` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });

        Self {
            location,
            checksums,
        }
    }
}

impl KdlWrite for Archive {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.location.to_string());
        self.checksums.write(node);
    }
}
