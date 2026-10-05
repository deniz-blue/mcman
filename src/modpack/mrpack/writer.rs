use std::{
    collections::BTreeMap,
    io::{Seek, Write},
};

use zip::{write::FileOptions, DateTime, ZipWriter};

use crate::{
    core::relative_path::RelativePath,
    modpack::mrpack::{
        error::MrpackError,
        index::{MrpackFile, MrpackIndex, FORMAT_VERSION, GAME, INDEX_NAME},
        override_directory,
    },
    platform::Side,
};

pub struct MrpackHeader {
    pub name: String,
    pub version_id: String,
    pub summary: Option<String>,
    pub dependencies: BTreeMap<String, String>,
}

pub struct MrpackWriter<W: Write + Seek> {
    archive: ZipWriter<W>,
    files: Vec<MrpackFile>,
}

impl<W: Write + Seek> MrpackWriter<W> {
    pub fn new(sink: W) -> Self {
        Self {
            archive: ZipWriter::new(sink),
            files: Vec::new(),
        }
    }

    pub fn add_download(&mut self, file: MrpackFile) {
        self.files.push(file);
    }

    pub fn add_override(
        &mut self,
        path: &RelativePath,
        side: Option<Side>,
        bytes: &[u8],
    ) -> Result<(), MrpackError> {
        let name = format!("{}/{path}", override_directory(side));

        self.write_entry(&name, bytes)
    }

    pub fn finish(mut self, header: MrpackHeader) -> Result<W, MrpackError> {
        self.files.sort_by(|left, right| left.path.cmp(&right.path));

        let index = MrpackIndex {
            format_version: FORMAT_VERSION,
            game: GAME.to_owned(),
            version_id: header.version_id,
            name: header.name,
            summary: header.summary,
            files: std::mem::take(&mut self.files),
            dependencies: header.dependencies,
        };

        let json = serde_json::to_vec_pretty(&index).map_err(MrpackError::WriteIndex)?;
        self.write_entry(INDEX_NAME, &json)?;

        Ok(self.archive.finish()?)
    }

    fn write_entry(&mut self, name: &str, bytes: &[u8]) -> Result<(), MrpackError> {
        let options = FileOptions::default().last_modified_time(DateTime::default());
        self.archive.start_file(name, options)?;
        self.archive
            .write_all(bytes)
            .map_err(|source| MrpackError::Write {
                name: name.to_owned(),
                source,
            })
    }
}
