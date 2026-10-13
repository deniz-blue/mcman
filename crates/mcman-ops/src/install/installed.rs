use std::path::{Path, PathBuf};

use mcman_io::fs::{read_text_if_exists, write_atomically, FsError};
use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::package_cache::ObjectFile;

pub const STATE_FILE_NAME: &str = ".mcman.state.json";
const STATE_VERSION: u32 = 1;

#[derive(Debug, Error, Diagnostic)]
pub enum StateFileError {
    #[error("could not parse `{}`", .path.display())]
    #[diagnostic(code(mcman::state_parse))]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("`{}` is version {found}, but this mcman reads version {STATE_VERSION}", .path.display())]
    #[diagnostic(code(mcman::state_version))]
    Version { path: PathBuf, found: u32 },

    #[error("could not encode `{}`", .path.display())]
    #[diagnostic(code(mcman::state_encode))]
    Encode {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),
}

#[derive(Serialize, Deserialize)]
struct StateFile<T> {
    version: u32,
    installed: T,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct InstalledTargets {
    pub targets: Vec<InstalledTarget>,
}

impl InstalledTargets {
    pub fn get(&self, name: &str) -> Option<&InstalledTarget> {
        self.targets.iter().find(|target| target.name == name)
    }

    pub fn set(&mut self, target: InstalledTarget) {
        match self
            .targets
            .iter_mut()
            .find(|held| held.name == target.name)
        {
            Some(held) => *held = target,
            None => self.targets.push(target),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.targets.retain(|target| target.name != name);
    }
}

pub(super) fn state_path(manifest: &Path) -> PathBuf {
    manifest.with_file_name(STATE_FILE_NAME)
}

pub async fn load_installed(manifest: &Path) -> Result<InstalledTargets, StateFileError> {
    let path = state_path(manifest);
    let Some(text) = read_text_if_exists(&path).await? else {
        return Ok(InstalledTargets::default());
    };

    let state: StateFile<Vec<InstalledTarget>> = match serde_json::from_str(&text) {
        Ok(state) => state,
        Err(source) => return Err(StateFileError::Parse { path, source }),
    };

    if state.version != STATE_VERSION {
        return Err(StateFileError::Version {
            path,
            found: state.version,
        });
    }

    Ok(InstalledTargets {
        targets: state.installed,
    })
}

pub async fn write_installed(
    manifest: &Path,
    installed: &InstalledTargets,
) -> Result<(), StateFileError> {
    let path = state_path(manifest);
    let state = StateFile {
        version: STATE_VERSION,
        installed: installed.targets.as_slice(),
    };

    match serde_json::to_vec_pretty(&state) {
        Ok(json) => Ok(write_atomically(&path, &json).await?),
        Err(source) => Err(StateFileError::Encode { path, source }),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InstalledTarget {
    pub name: String,
    pub root: PathBuf,
    pub files: Vec<ObjectFile>,
}

impl InstalledTarget {
    pub fn files_not_in(&self, other: &InstalledTarget) -> Vec<ObjectFile> {
        self.files
            .iter()
            .filter(|file| !other.files.iter().any(|kept| kept.path == file.path))
            .cloned()
            .collect()
    }
}
