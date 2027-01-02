use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use mcman_io::checksum::Checksums;

use crate::{replay::replayed, EditError, FileRewrite};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileContents {
    Text(String),
    Digest(String),
    Download {
        url: String,
        checksums: Checksums,
        stored: Option<PathBuf>,
    },
}

impl FileContents {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

impl From<String> for FileContents {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for FileContents {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

pub(crate) type FilesByPath = BTreeMap<String, FileContents>;

#[derive(Clone)]
pub(crate) struct PackFiles {
    root: PathBuf,
    original: FilesByPath,
    pub current: FilesByPath,
}

impl PackFiles {
    pub fn new(root: PathBuf, files: FilesByPath) -> Self {
        Self {
            root,
            original: files.clone(),
            current: files,
        }
    }

    pub fn text(&self, path: &str) -> Option<&str> {
        self.current.get(path).and_then(FileContents::text)
    }

    pub fn changed_paths(&self) -> impl Iterator<Item = &String> {
        let paths: BTreeSet<&String> = self.original.keys().chain(self.current.keys()).collect();

        paths
            .into_iter()
            .filter(|path| self.original.get(*path) != self.current.get(*path))
    }

    pub fn change_to<'a>(&self, path: &str, changes: &'a [FileRewrite]) -> Option<&'a FileRewrite> {
        let path = self.root.join(path);

        changes.iter().find(|change| change.path == path)
    }

    pub fn changes(&self, written_last: &[&str]) -> Vec<FileRewrite> {
        let mut paths: Vec<&String> = self.changed_paths().collect();
        paths.sort_by_key(|path| written_last.iter().position(|last| *path == last));

        paths
            .into_iter()
            .map(|path| FileRewrite {
                path: self.root.join(path),
                before: self.original.get(path).cloned(),
                after: self.current.get(path).cloned(),
            })
            .collect()
    }

    pub fn replayed(
        &self,
        changes: &[FileRewrite],
        rebuilt: &[&str],
    ) -> Result<FilesByPath, EditError> {
        let mut files = self.current.clone();

        for change in changes {
            let path = change
                .path
                .strip_prefix(&self.root)
                .map_err(|error| EditError::Invalid(error.to_string()))?;
            let path = path.to_string_lossy().into_owned();
            if rebuilt.contains(&path.as_str()) {
                continue;
            }
            match replayed(change, files.get(&path))? {
                Some(contents) => files.insert(path, contents),
                None => files.remove(&path),
            };
        }

        Ok(files)
    }
}
