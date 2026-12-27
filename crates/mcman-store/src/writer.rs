use std::{
    fmt::Display,
    io,
    pin::Pin,
    task::{ready, Context, Poll},
};

use mcman_io::{
    checksum::{ChecksumHasher, Checksums},
    fs::FsError,
};
use tempfile::NamedTempFile;
use tokio::io::{AsyncWrite, AsyncWriteExt};

use crate::{ObjectKey, ObjectStore, StoreError, StoredObject};

impl ObjectStore {
    pub fn write(&self) -> Result<ObjectWriter, StoreError> {
        let staged = self.tmp_file()?;
        let file = staged
            .reopen()
            .map_err(FsError::wrap("could not open", staged.path()))?;

        Ok(ObjectWriter {
            objects: self.clone(),
            file: tokio::fs::File::from_std(file),
            staged,
            hasher: blake3::Hasher::new(),
            expected: None,
            size: 0,
        })
    }
}

#[derive(Debug)]
pub struct ObjectWriter {
    objects: ObjectStore,
    staged: NamedTempFile,
    file: tokio::fs::File,
    hasher: blake3::Hasher,
    expected: Option<ExpectedChecksums>,
    size: u64,
}

impl ObjectWriter {
    pub fn expect(self, subject: impl Display, expected: &Checksums) -> Self {
        debug_assert_eq!(self.size, 0, "expect is called before anything is written");
        let (algorithm, _) = expected.strongest();

        Self {
            expected: Some(ExpectedChecksums {
                subject: subject.to_string(),
                checksums: expected.clone(),
                hasher: ChecksumHasher::new([algorithm]),
            }),
            ..self
        }
    }

    pub async fn finish(mut self) -> Result<StoredObject, StoreError> {
        let verified = self.expected.map(ExpectedChecksums::check).transpose()?;

        let key = ObjectKey(self.hasher.finalize());
        if !self.objects.exists(&key).await? {
            let path = self.staged.path();
            self.file
                .flush()
                .await
                .map_err(FsError::wrap("could not write to", path))?;
            self.file
                .sync_all()
                .await
                .map_err(FsError::wrap("could not write to", path))?;
            drop(self.file);

            let staged = self.staged.into_temp_path();
            self.objects.adopt(&staged, &key).await?;
        }

        let stored = StoredObject {
            key,
            size: self.size,
        };
        if let Some(verified) = verified {
            self.objects.record_checksums(&stored, &verified).await?;
        }

        Ok(stored)
    }

    fn record(&mut self, bytes: &[u8]) {
        self.hasher.update(bytes);
        self.size += bytes.len() as u64;
        if let Some(expected) = &mut self.expected {
            expected.hasher.update(bytes);
        }
    }

    fn write_failed(&self, error: io::Error) -> io::Error {
        let path = self.staged.path();
        io::Error::new(
            error.kind(),
            FsError::wrap("could not write to", path)(error),
        )
    }
}

impl AsyncWrite for ObjectWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let writer = self.get_mut();
        let written = ready!(Pin::new(&mut writer.file).poll_write(cx, bytes))
            .map_err(|error| writer.write_failed(error))?;
        writer.record(&bytes[..written]);

        Poll::Ready(Ok(written))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let writer = self.get_mut();
        Pin::new(&mut writer.file)
            .poll_flush(cx)
            .map_err(|error| writer.write_failed(error))
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let writer = self.get_mut();
        Pin::new(&mut writer.file)
            .poll_shutdown(cx)
            .map_err(|error| writer.write_failed(error))
    }
}

#[derive(Debug)]
struct ExpectedChecksums {
    subject: String,
    checksums: Checksums,
    hasher: ChecksumHasher,
}

impl ExpectedChecksums {
    fn check(self) -> Result<Checksums, StoreError> {
        let found = self.hasher.finish();

        match self.checksums.mismatch(self.subject, &found) {
            Some(mismatch) => Err(StoreError::Checksum(Box::new(mismatch))),
            None => Ok(found),
        }
    }
}
