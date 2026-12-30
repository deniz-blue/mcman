use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mcman_io::{fs::paths_in_if_exists, location::Location, relative_path::RelativePath};
use mcman_modpack::packwiz::PackwizListedMetafile;

use crate::{Instance, MmcError};

const MODS: &str = "mods";
// Prism keeps what it knows about a mod in `mods/.index`, one packwiz metafile each.
const INDEX: &str = ".index";
const METAFILE: &str = ".pw.toml";
const DISABLED: &str = ".disabled";

#[derive(Clone, Debug)]
pub struct IndexEntry {
    pub path: PathBuf,
    pub metafile: PackwizListedMetafile,
}

impl Instance {
    pub fn index_of(&self, content_folder: &str) -> Result<Vec<IndexEntry>, MmcError> {
        let relative = Path::new(content_folder).join(INDEX);
        let index = self.game_folder().join(&relative);
        let mut found = Vec::new();
        for path in paths_in_if_exists(&index)? {
            let name = path.file_name().unwrap_or_default().to_owned();
            if !name.to_string_lossy().ends_with(METAFILE) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let location = Location::Path(path);
            let Ok(metafile) = PackwizListedMetafile::parse(&location, &bytes) else {
                continue;
            };
            found.push(IndexEntry {
                path: relative.join(name),
                metafile,
            });
        }
        found.sort_by(|one, other| one.path.cmp(&other.path));

        Ok(found)
    }

    pub fn index_entries_of_gone_mods<'a>(
        &self,
        removed: impl IntoIterator<Item = &'a RelativePath>,
    ) -> Result<Vec<PathBuf>, MmcError> {
        let removed: HashSet<&Path> = removed.into_iter().map(RelativePath::as_path).collect();
        let mods = self.game_folder().join(MODS);

        Ok(self
            .index_of(MODS)?
            .into_iter()
            .filter(|entry| {
                let filename = entry.metafile.filename().to_string();
                let was_removed = removed.contains(Path::new(MODS).join(&filename).as_path());
                let is_still_there = mods.join(&filename).exists()
                    || mods.join(format!("{filename}{DISABLED}")).exists();

                was_removed && !is_still_there
            })
            .map(|entry| entry.path)
            .collect())
    }
}
