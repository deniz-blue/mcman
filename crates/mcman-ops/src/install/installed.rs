use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{read_text_if_exists, write_atomically, FsError},
    relative_path::RelativePath,
};
use mcman_store::ObjectKey;
use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use mcman_resolve::package_cache::object_file::ObjectFile;

pub const STATE_FILE_NAME: &str = ".mcman.state.json";
const STATE_VERSION: u32 = 1;

pub async fn ignore_state_file(gitignore: &Path) -> Result<bool, FsError> {
    let existing = read_text_if_exists(gitignore).await?.unwrap_or_default();
    let already_ignored = existing
        .lines()
        .any(|line| line.trim().trim_start_matches('/') == STATE_FILE_NAME);

    if already_ignored {
        return Ok(false);
    }

    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let contents = format!("{existing}{separator}{STATE_FILE_NAME}\n");
    write_atomically(gitignore, contents.as_bytes()).await?;

    Ok(true)
}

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
struct StateFile {
    version: u32,
    installed: Vec<InstalledTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    instance_builds: Vec<InstalledTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    picked_instances: Vec<PickedInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickedInstance {
    pub target: String,
    pub folder: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct InstalledTargets {
    pub targets: Vec<InstalledTarget>,
    pub instance_builds: Vec<InstalledTarget>,
    pub picked_instances: Vec<PickedInstance>,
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

    pub fn instance_build(&self, game_folder: &Path) -> Option<&InstalledTarget> {
        self.instance_builds
            .iter()
            .find(|build| build.root == game_folder)
    }

    pub fn set_instance_build(&mut self, build: InstalledTarget) {
        self.instance_builds.retain(|held| held.root != build.root);
        self.instance_builds.push(build);
    }

    pub fn picked_instance(&self, target: &str) -> Option<&Path> {
        self.picked_instances
            .iter()
            .find(|picked| picked.target == target)
            .map(|picked| picked.folder.as_path())
    }

    pub fn pick_instance(&mut self, target: &str, folder: &Path) {
        self.picked_instances
            .retain(|picked| picked.target != target);
        self.picked_instances.push(PickedInstance {
            target: target.to_owned(),
            folder: folder.to_owned(),
        });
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

    InstalledTargets::from_state_file(&path, &text)
}

pub async fn write_installed(
    manifest: &Path,
    installed: &InstalledTargets,
) -> Result<(), StateFileError> {
    let path = state_path(manifest);
    let json = installed.to_state_file(&path)?;

    Ok(write_unless_same(&path, &json).await?)
}

async fn write_unless_same(path: &Path, text: &str) -> Result<(), FsError> {
    if read_text_if_exists(path).await?.as_deref() == Some(text) {
        Ok(())
    } else {
        write_atomically(path, text.as_bytes()).await
    }
}

impl InstalledTargets {
    pub(crate) fn from_state_file(path: &Path, text: &str) -> Result<Self, StateFileError> {
        let state: StateFile = match serde_json::from_str(text) {
            Ok(state) => state,
            Err(source) => {
                let path = path.to_owned();
                return Err(StateFileError::Parse { path, source });
            }
        };

        if state.version != STATE_VERSION {
            return Err(StateFileError::Version {
                path: path.to_owned(),
                found: state.version,
            });
        }

        Ok(InstalledTargets {
            targets: state.installed,
            instance_builds: state.instance_builds,
            picked_instances: state.picked_instances,
        })
    }

    pub(crate) fn to_state_file(&self, path: &Path) -> Result<String, StateFileError> {
        let state = StateFile {
            version: STATE_VERSION,
            installed: self.targets.clone(),
            instance_builds: self.instance_builds.clone(),
            picked_instances: self.picked_instances.clone(),
        };

        serde_json::to_string_pretty(&state).map_err(|source| {
            let path = path.to_owned();
            StateFileError::Encode { path, source }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InstalledTarget {
    pub name: String,
    pub root: PathBuf,
    pub files: Vec<ObjectFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_before_first_build: Vec<HashedFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out_for_own_mods: Vec<HashedFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashedFile {
    pub path: RelativePath,
    pub key: ObjectKey,
}

impl InstalledTarget {
    pub fn key_at_last_build(&self, path: &RelativePath) -> Option<&ObjectKey> {
        let written = self.files.iter().map(|file| (&file.path, &file.object.key));
        let left_out = self
            .left_out_for_own_mods
            .iter()
            .map(|file| (&file.path, &file.key));

        written
            .chain(left_out)
            .find(|(known, _)| *known == path)
            .map(|(_, key)| key)
    }

    pub fn was_there_before_first_build(&self, path: &RelativePath, key: &ObjectKey) -> bool {
        self.files_before_first_build
            .iter()
            .any(|file| file.path == *path && file.key == *key)
    }

    pub fn files_not_in(&self, other: &InstalledTarget) -> Vec<ObjectFile> {
        self.files
            .iter()
            .filter(|file| !other.files.iter().any(|kept| kept.path == file.path))
            .cloned()
            .collect()
    }
}
