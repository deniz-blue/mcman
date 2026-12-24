use std::{
    collections::HashSet,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use mcman_io::{fs::FsError, relative_path::RelativePath};
use serde::Deserialize;

use crate::{Instance, MmcError};

const MODS: &str = "mods";
// Prism keeps what it knows about a mod in `mods/.index`, one packwiz metafile each.
const INDEX: &str = ".index";
const METAFILE: &str = ".pw.toml";
const DISABLED: &str = ".disabled";

#[derive(Deserialize)]
struct Metafile {
    filename: String,
}

impl Instance {
    pub fn index_entries_of_gone_mods<'a>(
        &self,
        removed: impl IntoIterator<Item = &'a RelativePath>,
    ) -> Result<Vec<PathBuf>, MmcError> {
        let removed: HashSet<&Path> = removed.into_iter().map(RelativePath::as_path).collect();
        let mods = self.game_folder().join(MODS);
        let index = mods.join(INDEX);
        let entries = match std::fs::read_dir(&index) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(FsError::wrap("could not read", index)(error).into()),
        };

        let mut found = Vec::new();
        for entry in entries {
            let entry = entry.map_err(FsError::wrap("could not read", &index))?;
            let name = entry.file_name();
            if !name.to_string_lossy().ends_with(METAFILE) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(Metafile { filename }) = toml::from_str(&text) else {
                continue;
            };
            let was_removed = removed.contains(Path::new(MODS).join(&filename).as_path());
            let is_still_there = mods.join(&filename).exists()
                || mods.join(format!("{filename}{DISABLED}")).exists();
            if was_removed && !is_still_there {
                found.push(Path::new(MODS).join(INDEX).join(name));
            }
        }
        found.sort();

        Ok(found)
    }
}
