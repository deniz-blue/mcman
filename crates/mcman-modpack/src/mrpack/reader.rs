use std::{
    collections::BTreeMap,
    io::{Read, Seek},
};

use mcman_io::relative_path::RelativePath;
use zip::{result::ZipError, ZipArchive};

use crate::{
    mrpack::{
        error::MrpackError,
        index::{MrpackFile, MrpackIndex, FORMAT_VERSION, GAME, INDEX_NAME},
        override_path, MrpackOverrideEntry, OverrideFolder,
    },
    Side,
};

pub struct MrpackReader<R: Read + Seek> {
    pub index: MrpackIndex,
    archive: ZipArchive<R>,
}

impl<R: Read + Seek> MrpackReader<R> {
    pub fn open(mut archive: ZipArchive<R>) -> Result<Self, MrpackError> {
        let index: MrpackIndex = {
            let entry = archive.by_name(INDEX_NAME).map_err(|error| match error {
                ZipError::FileNotFound => MrpackError::NoIndex,
                error => MrpackError::Zip(error),
            })?;
            serde_json::from_reader(entry).map_err(MrpackError::ReadIndex)?
        };

        if index.format_version != FORMAT_VERSION {
            return Err(MrpackError::UnsupportedFormat {
                version: index.format_version,
            });
        }

        if index.game != GAME {
            return Err(MrpackError::NotMinecraft { game: index.game });
        }

        Ok(Self { index, archive })
    }

    pub fn files(&self, side: Option<Side>) -> impl Iterator<Item = &MrpackFile> {
        self.index
            .files
            .iter()
            .filter(move |file| side.is_none_or(|side| file.supports(side)))
    }

    pub fn override_entries(
        &mut self,
        side: Option<Side>,
    ) -> Result<Vec<MrpackOverrideEntry>, MrpackError> {
        let mut chosen: BTreeMap<RelativePath, (OverrideFolder, MrpackOverrideEntry)> =
            BTreeMap::new();

        for index in 0..self.archive.len() {
            let entry = self.archive.by_index(index)?;
            if entry.is_dir() {
                continue;
            }

            let Some((folder, path)) = override_path(entry.name(), side) else {
                continue;
            };
            let path = RelativePath::parse(path)?;
            let shadowed = chosen.get(&path).is_some_and(|(chosen_folder, _)| {
                *chosen_folder == OverrideFolder::Side && folder == OverrideFolder::Shared
            });

            if !shadowed {
                let chosen_entry = MrpackOverrideEntry {
                    name: RelativePath::parse(entry.name())?,
                    path: path.clone(),
                    executable: entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0),
                };
                chosen.insert(path, (folder, chosen_entry));
            }
        }

        Ok(chosen.into_values().map(|(_, entry)| entry).collect())
    }

    pub fn read_entry(&mut self, name: &RelativePath) -> Result<Vec<u8>, MrpackError> {
        let name = name.to_string();
        let mut entry = self.archive.by_name(&name).map_err(|error| match error {
            ZipError::FileNotFound => MrpackError::MissingEntry { name: name.clone() },
            error => MrpackError::Zip(error),
        })?;
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut bytes)
            .map_err(|source| MrpackError::Read { name, source })?;

        Ok(bytes)
    }
}
