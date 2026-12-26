use std::{io, path::Path};

use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

use crate::fs::{self, parent_or_current, FsError};

pub struct StagedFile {
    staged: NamedTempFile,
    file: tokio::fs::File,
}

impl StagedFile {
    pub async fn create_beside(destination: &Path) -> Result<Self, FsError> {
        fs::create_parent(destination).await?;
        let directory = parent_or_current(destination);
        let staged = create_staged_file(directory)
            .map_err(FsError::wrap("could not create a file in", directory))?;
        let file = staged
            .as_file()
            .try_clone()
            .map_err(FsError::wrap("could not write to", staged.path()))?;

        Ok(Self {
            staged,
            file: tokio::fs::File::from_std(file),
        })
    }

    pub fn writer(&self) -> Result<std::fs::File, FsError> {
        self.staged
            .as_file()
            .try_clone()
            .map_err(FsError::wrap("could not write to", self.staged.path()))
    }

    pub async fn write_all(&mut self, bytes: &[u8]) -> Result<(), FsError> {
        self.file
            .write_all(bytes)
            .await
            .map_err(FsError::wrap("could not write to", self.staged.path()))
    }

    pub async fn persist(self, destination: &Path) -> Result<(), FsError> {
        let staged_path = self.staged.path().to_owned();
        self.file
            .sync_all()
            .await
            .map_err(FsError::wrap("could not write to", &staged_path))?;

        if let Some(existing) = fs::metadata_if_exists(destination).await? {
            self.file
                .set_permissions(existing.permissions())
                .await
                .map_err(FsError::wrap("could not set permissions on", &staged_path))?;
        }

        self.staged
            .persist(destination)
            .map_err(|error| FsError::wrap("could not move into", destination)(error.error))?;

        Ok(())
    }
}

// tempfile creates files 0600 unless given a mode, and open(2) applies the umask to the mode given here.
#[cfg(unix)]
fn create_staged_file(directory: &Path) -> io::Result<NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;

    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o666))
        .tempfile_in(directory)
}

#[cfg(not(unix))]
fn create_staged_file(directory: &Path) -> io::Result<NamedTempFile> {
    NamedTempFile::new_in(directory)
}
