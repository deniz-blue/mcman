use std::io::{self, Read, Seek, Write};

use zip::ZipWriter;

use crate::{
    curseforge::{
        error::CurseForgePackError,
        manifest::{
            CurseForgeManifest, CurseForgeManifestFile, CurseForgeManifestType,
            CurseForgeMinecraft, CurseForgeModLoader, MANIFEST_NAME, MANIFEST_VERSION, OVERRIDES,
        },
    },
    zip_entries::{start_entry, OverrideFile},
};

pub struct CurseForgeHeader {
    pub name: String,
    pub version: String,
    pub author: String,
    pub minecraft: String,
    pub mod_loaders: Vec<String>,
}

pub struct CurseForgeWriter<W: Write + Seek> {
    archive: ZipWriter<W>,
    files: Vec<CurseForgeManifestFile>,
}

impl<W: Write + Seek> CurseForgeWriter<W> {
    pub fn new(sink: W) -> Self {
        Self {
            archive: ZipWriter::new(sink),
            files: Vec::new(),
        }
    }

    pub fn add_project_file(&mut self, project_id: u64, file_id: u64) {
        self.files.push(CurseForgeManifestFile {
            project_id,
            file_id,
            required: true,
        });
    }

    pub fn add_override(
        &mut self,
        file: OverrideFile<impl Read>,
    ) -> Result<(), CurseForgePackError> {
        let name = format!("{OVERRIDES}/{}", file.path);

        self.write_entry(&name, file.contents, file.executable)
    }

    pub fn finish(mut self, header: CurseForgeHeader) -> Result<W, CurseForgePackError> {
        self.files
            .sort_by_key(|file| (file.project_id, file.file_id));

        let mod_loaders = header
            .mod_loaders
            .into_iter()
            .enumerate()
            .map(|(index, id)| CurseForgeModLoader {
                id,
                primary: index == 0,
            })
            .collect();
        let manifest = CurseForgeManifest {
            minecraft: CurseForgeMinecraft {
                version: header.minecraft,
                mod_loaders,
            },
            manifest_type: CurseForgeManifestType::MinecraftModpack,
            manifest_version: MANIFEST_VERSION,
            name: header.name,
            version: header.version,
            author: header.author,
            files: std::mem::take(&mut self.files),
            overrides: OVERRIDES.to_owned(),
        };

        let json =
            serde_json::to_vec_pretty(&manifest).map_err(CurseForgePackError::WriteManifest)?;
        self.write_entry(MANIFEST_NAME, json.as_slice(), false)?;

        Ok(self.archive.finish()?)
    }

    fn write_entry(
        &mut self,
        name: &str,
        mut contents: impl Read,
        executable: bool,
    ) -> Result<(), CurseForgePackError> {
        start_entry(&mut self.archive, name, executable)?;
        io::copy(&mut contents, &mut self.archive).map_err(|source| {
            CurseForgePackError::Write {
                name: name.to_owned(),
                source,
            }
        })?;

        Ok(())
    }
}
