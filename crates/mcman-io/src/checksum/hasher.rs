use std::path::Path;

use digest::DynDigest;

use crate::{
    checksum::{ChecksumAlgorithm, Checksums},
    fs::{ChunkReader, FsError},
};

pub struct ChecksumHasher {
    hashers: Vec<(ChecksumAlgorithm, Box<dyn DynDigest + Send>)>,
}

impl ChecksumHasher {
    pub fn new<const N: usize>(algorithms: [ChecksumAlgorithm; N]) -> Self {
        const { assert!(N > 0, "Checksums is never empty") };

        Self {
            hashers: algorithms
                .into_iter()
                .map(|algorithm| (algorithm, algorithm.hasher()))
                .collect(),
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for (_, hasher) in &mut self.hashers {
            hasher.update(bytes);
        }
    }

    pub async fn digest_file(mut self, path: &Path) -> Result<Checksums, FsError> {
        let mut reader = ChunkReader::open(path).await?;

        while let Some(chunk) = reader.next_chunk().await? {
            self.update(chunk);
        }

        Ok(self.finish())
    }

    pub fn finish(self) -> Checksums {
        Checksums(
            self.hashers
                .into_iter()
                .map(|(algorithm, hasher)| (algorithm, hex::encode(hasher.finalize())))
                .collect(),
        )
    }
}
