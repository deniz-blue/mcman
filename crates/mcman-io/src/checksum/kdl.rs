use std::collections::BTreeMap;

use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlWrite, Reader, ValueKind};

use crate::checksum::{check_digest, ChecksumAlgorithm, Checksums};

const SHA1: EntryDescription = digest_entry(ChecksumAlgorithm::Sha1);
const SHA256: EntryDescription = digest_entry(ChecksumAlgorithm::Sha256);
const SHA512: EntryDescription = digest_entry(ChecksumAlgorithm::Sha512);

const fn digest_entry(algorithm: ChecksumAlgorithm) -> EntryDescription {
    let meaning = match algorithm {
        ChecksumAlgorithm::Sha1 => "the file's SHA-1, to check the download against",
        ChecksumAlgorithm::Sha256 => "the file's SHA-256, to check the download against",
        ChecksumAlgorithm::Sha512 => "the file's SHA-512, to check the download against",
    };

    EntryDescription::new(algorithm.name(), ValueKind::Text, meaning)
}

fn entry_of(algorithm: ChecksumAlgorithm) -> &'static EntryDescription {
    match algorithm {
        ChecksumAlgorithm::Sha1 => &SHA1,
        ChecksumAlgorithm::Sha256 => &SHA256,
        ChecksumAlgorithm::Sha512 => &SHA512,
    }
}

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
    let digest = reader.property(entry_of(algorithm))?;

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
