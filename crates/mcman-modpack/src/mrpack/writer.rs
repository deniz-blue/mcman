use std::{
    collections::BTreeMap,
    io::{self, Read, Seek, Write},
};

use mcman_types::Side;
use zip::ZipWriter;

use crate::{
    mrpack::{
        error::MrpackError,
        index::{MrpackFile, MrpackGame, MrpackIndex, FORMAT_VERSION, INDEX_NAME},
        override_directory,
    },
    zip_entries::{start_entry, OverrideFile},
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
        file: OverrideFile<impl Read>,
        side: Side,
    ) -> Result<(), MrpackError> {
        let name = format!("{}/{}", override_directory(side), file.path);

        self.write_entry(&name, file.contents, file.executable)
    }

    pub fn finish(mut self, header: MrpackHeader) -> Result<W, MrpackError> {
        self.files.sort_by(|left, right| left.path.cmp(&right.path));

        let index = MrpackIndex {
            format_version: FORMAT_VERSION,
            game: MrpackGame::Minecraft,
            version_id: header.version_id,
            name: header.name,
            summary: header.summary,
            files: std::mem::take(&mut self.files),
            dependencies: header.dependencies,
        };

        let json = serde_json::to_vec_pretty(&index).map_err(MrpackError::WriteIndex)?;
        self.write_entry(INDEX_NAME, json.as_slice(), false)?;

        Ok(self.archive.finish()?)
    }

    fn write_entry(
        &mut self,
        name: &str,
        mut contents: impl Read,
        executable: bool,
    ) -> Result<(), MrpackError> {
        start_entry(&mut self.archive, name, executable)?;
        io::copy(&mut contents, &mut self.archive).map_err(|source| MrpackError::Write {
            name: name.to_owned(),
            source,
        })?;

        Ok(())
    }
}
