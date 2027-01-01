use std::{
    fs::File,
    io::{self, Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use mcman_io::{folder_or_zip::FolderOrZip, fs::FsError};
use mcman_jar::{DeclaredMod, JarMetadata};
use miette::{IntoDiagnostic, Result};

const PREVIEWED_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewedFile {
    OnDisk(PathBuf),
    Zipped { archive: PathBuf, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilePreview {
    Text { text: String, is_cut: bool },
    Jar(Box<DeclaredMod>),
    Binary { size: u64 },
}

impl PreviewedFile {
    pub fn path(&self) -> PathBuf {
        match self {
            Self::OnDisk(path) => path.clone(),
            Self::Zipped { archive, name } => archive.join(name),
        }
    }

    pub fn preview(&self) -> Result<FilePreview> {
        let is_a_jar = self
            .path()
            .extension()
            .is_some_and(|extension| extension == "jar");

        match self {
            Self::OnDisk(path) => Self::preview_on_disk(path, is_a_jar),
            Self::Zipped { archive, name } => Self::preview_zipped(archive, name, is_a_jar),
        }
    }

    fn preview_zipped(archive: &Path, name: &str, is_a_jar: bool) -> Result<FilePreview> {
        let mut zip = FolderOrZip::open(archive)?;
        if is_a_jar {
            let jar = zip.read(name)?;
            let size = jar.len() as u64;

            return Ok(FilePreview::of_jar(Cursor::new(jar), size));
        }
        let (size, contents) = zip.entry(name)?;

        FilePreview::of_first_bytes(contents, size).into_diagnostic()
    }

    fn preview_on_disk(path: &Path, is_a_jar: bool) -> Result<FilePreview> {
        let unreadable = || FsError::wrap("could not read", path);
        let file = File::open(path).map_err(unreadable())?;
        let size = file.metadata().map_err(unreadable())?.len();
        if is_a_jar {
            return Ok(FilePreview::of_jar(file, size));
        }

        Ok(FilePreview::of_first_bytes(file, size).map_err(unreadable())?)
    }
}

impl FilePreview {
    fn of_jar(jar: impl Read + Seek, size: u64) -> Self {
        let declared = JarMetadata::read(jar)
            .ok()
            .and_then(|metadata| metadata.files.into_iter().flat_map(|(_, mods)| mods).next());

        match declared {
            Some(declared) => Self::Jar(Box::new(declared)),
            None => Self::Binary { size },
        }
    }

    fn of_first_bytes(contents: impl Read, size: u64) -> io::Result<Self> {
        let mut start = Vec::new();
        contents.take(PREVIEWED_BYTES).read_to_end(&mut start)?;

        Ok(if start.contains(&0) {
            Self::Binary { size }
        } else {
            Self::Text {
                text: String::from_utf8_lossy(&start).into_owned(),
                is_cut: size > PREVIEWED_BYTES,
            }
        })
    }
}
