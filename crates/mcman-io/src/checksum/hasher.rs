use std::{
    fmt, io,
    path::Path,
    pin::Pin,
    task::{Context, Poll},
};

use digest::DynDigest;
use tokio::io::AsyncWrite;

use crate::{
    checksum::{ChecksumAlgorithm, Checksums},
    fs::FsError,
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
        let mut file = tokio::fs::File::open(path)
            .await
            .map_err(FsError::wrap("could not read", path))?;
        tokio::io::copy(&mut file, &mut self)
            .await
            .map_err(FsError::wrap("could not read", path))?;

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

impl fmt::Debug for ChecksumHasher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.hashers.iter().map(|(algorithm, _)| algorithm))
            .finish()
    }
}

impl io::Write for ChecksumHasher {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl AsyncWrite for ChecksumHasher {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.get_mut().update(bytes);
        Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
