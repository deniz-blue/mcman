use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use zip::ZipArchive;

use crate::{
    checksum::ChecksumAlgorithm,
    fs::{path_inside, FsError},
};

pub const FILE_DIGEST: ChecksumAlgorithm = ChecksumAlgorithm::Sha256;

pub enum FolderOrZip {
    Folder(PathBuf),
    Zip(PathBuf, ZipArchive<File>),
}

pub fn open_zip(path: &Path) -> Result<ZipArchive<File>, FsError> {
    File::open(path)
        .and_then(|file| Ok(ZipArchive::new(file)?))
        .map_err(FsError::wrap("could not read", path))
}

pub fn unzip(archive: &Path, folder: &Path) -> Result<(), FsError> {
    open_zip(archive)?
        .extract(folder)
        .map_err(|error| FsError::wrap("could not unpack", archive)(error.into()))
}

impl FolderOrZip {
    pub fn open(path: &Path) -> Result<Self, FsError> {
        Ok(if path.is_dir() {
            Self::Folder(path.to_owned())
        } else {
            Self::Zip(path.to_owned(), open_zip(path)?)
        })
    }

    pub fn has(&self, name: &str) -> bool {
        match self {
            Self::Folder(folder) => folder.join(name).exists(),
            Self::Zip(_, zip) => zip.file_names().any(|listed| listed == name),
        }
    }

    pub fn entry(&mut self, name: &str) -> Result<(u64, Box<dyn Read + '_>), FsError> {
        match self {
            Self::Folder(folder) => {
                let path = folder.join(name);
                let (file, size) = path_inside(folder, name)
                    .and_then(File::open)
                    .and_then(|file| file.metadata().map(|found| (file, found.len())))
                    .map_err(FsError::wrap("could not read", path))?;

                Ok((size, Box::new(file)))
            }
            Self::Zip(archive, zip) => {
                let entry = zip.by_name(name).map_err(|error| {
                    FsError::wrap("could not read", archive.join(name))(error.into())
                })?;

                Ok((entry.size(), Box::new(entry)))
            }
        }
    }

    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, FsError> {
        let path = match self {
            Self::Folder(path) | Self::Zip(path, _) => path.join(name),
        };
        let mut bytes = Vec::new();
        self.entry(name)?
            .1
            .read_to_end(&mut bytes)
            .map_err(FsError::wrap("could not read", path))?;

        Ok(bytes)
    }

    pub fn digest(&mut self, name: &str) -> Result<String, FsError> {
        match self {
            Self::Folder(_) => Ok(FILE_DIGEST.digest(&self.read(name)?)),
            Self::Zip(archive, zip) => {
                let entry = zip.by_name(name).map_err(|error| {
                    FsError::wrap("could not read", archive.join(name))(error.into())
                })?;

                Ok(format!("crc32:{:08x}:{}", entry.crc32(), entry.size()))
            }
        }
    }
}
