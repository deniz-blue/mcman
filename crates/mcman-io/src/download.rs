use std::path::Path;

use miette::Diagnostic;
use reqwest_middleware::ClientWithMiddleware;
use thiserror::Error;

use crate::{
    checksum::{ChecksumHasher, Checksums},
    fs::{self, FsError},
    http::{DownloadBody, DownloadError, DownloadedBody},
    staged_file::StagedFile,
};

#[derive(Clone, Debug)]
pub enum FileDownload {
    Downloaded(DownloadedBody),
    AlreadyPresent,
}

#[derive(Debug, Error, Diagnostic)]
pub enum FileDownloadError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Download(#[from] DownloadError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),
}

/// A file already at `destination` is kept when `expected_checksums` is given and it matches.
pub async fn download_file(
    http: &ClientWithMiddleware,
    url: &str,
    destination: &Path,
    expected_size: Option<u64>,
    expected_checksums: Option<&Checksums>,
) -> Result<FileDownload, FileDownloadError> {
    if let Some(expected) = expected_checksums {
        if is_present(destination, expected_size, expected).await? {
            return Ok(FileDownload::AlreadyPresent);
        }
    }

    let mut body = DownloadBody::open(http, url, expected_size, expected_checksums).await?;
    let mut staged = StagedFile::create_beside(destination).await?;

    while let Some(chunk) = body.next_chunk().await? {
        staged.write_all(&chunk).await?;
    }

    let downloaded = body.finish()?;
    staged.persist(destination).await?;

    Ok(FileDownload::Downloaded(downloaded))
}

async fn is_present(
    path: &Path,
    expected_size: Option<u64>,
    expected: &Checksums,
) -> Result<bool, FsError> {
    let Some(metadata) = fs::metadata_if_exists(path).await? else {
        return Ok(false);
    };

    if !metadata.is_file() || expected_size.is_some_and(|size| size != metadata.len()) {
        return Ok(false);
    }

    let (algorithm, _) = expected.strongest();
    let found = ChecksumHasher::new([algorithm]).digest_file(path).await?;

    Ok(expected.mismatch(path.display(), &found).is_none())
}
