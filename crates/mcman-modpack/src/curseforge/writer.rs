use std::io::{self, Read, Seek, Write};

use mcman_io::relative_path::RelativePath;
use zip::{write::FileOptions, ZipWriter};

use crate::{
    curseforge::{
        error::CurseForgePackError,
        manifest::{
            CurseForgeManifest, CurseForgeManifestFile, CurseForgeManifestType,
            CurseForgeMinecraft, CurseForgeModLoader, MANIFEST_NAME, MANIFEST_VERSION, OVERRIDES,
        },
    },
    mrpack::writer::entry_options,
};

pub struct CurseForgeHeader {
    pub name: String,
    pub version: String,
    pub author: String,
    pub minecraft: String,
    pub mod_loaders: Vec<String>,
}

pub struct CurseForgeOverride<R> {
    pub path: RelativePath,
    pub contents: R,
    pub executable: bool,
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
        file: CurseForgeOverride<impl Read>,
    ) -> Result<(), CurseForgePackError> {
        let name = format!("{OVERRIDES}/{}", file.path);
        let options = if file.executable {
            entry_options().unix_permissions(0o755)
        } else {
            entry_options()
        };

        self.write_entry(&name, file.contents, options)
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
        self.write_entry(MANIFEST_NAME, json.as_slice(), entry_options())?;

        Ok(self.archive.finish()?)
    }

    fn write_entry(
        &mut self,
        name: &str,
        mut contents: impl Read,
        options: FileOptions,
    ) -> Result<(), CurseForgePackError> {
        self.archive.start_file(name, options)?;
        io::copy(&mut contents, &mut self.archive).map_err(|source| {
            CurseForgePackError::Write {
                name: name.to_owned(),
                source,
            }
        })?;

        Ok(())
    }
}
