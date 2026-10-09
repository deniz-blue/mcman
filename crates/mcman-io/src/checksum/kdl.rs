use std::collections::BTreeMap;

use kdl::KdlNode;
use mcman_kdl::{KdlMaybeRead, KdlWrite, Reader};

use crate::checksum::{check_digest, ChecksumAlgorithm, Checksums};

impl KdlMaybeRead for Checksums {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let digests: BTreeMap<_, _> = ChecksumAlgorithm::ALL
            .into_iter()
            .filter_map(|algorithm| {
                read_digest(reader, algorithm).map(|digest| (algorithm, digest))
            })
            .collect();

        Self::try_from(digests).ok()
    }
}

fn read_digest(reader: &mut Reader, algorithm: ChecksumAlgorithm) -> Option<String> {
    let digest = reader.property(algorithm.name())?;

    match check_digest(algorithm, &digest) {
        Ok(()) => Some(digest),
        Err(error) => {
            reader.reject(error.to_string());
            None
        }
    }
}

impl KdlWrite for Checksums {
    fn write(&self, node: &mut KdlNode) {
        for (algorithm, digest) in self.iter() {
            node.push((algorithm.name(), digest));
        }
    }
}
