use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use mcman_io::fs::{canonicalize_if_exists, GIT_DIRECTORY};
use mcman_model::lockfile::lockfile_path;
use miette::{Diagnostic, Result};
use thiserror::Error;

use crate::install::{installed::state_path, InstalledTarget};

const BLACKLISTED_DIRECTORIES: &[&str] = &[GIT_DIRECTORY];

#[derive(Debug, Error, Diagnostic)]
#[error("target `{target}` lists `{}`, which mcman does not touch", .path.display())]
#[diagnostic(
    code(mcman::blacklisted_path),
    help("mcman never writes inside `.git`, or over the manifest, the lockfile or the state file")
)]
pub struct BlacklistedPath {
    pub target: String,
    pub path: PathBuf,
}

pub struct Blacklist {
    project_directory: PathBuf,
    project_files: Vec<PathBuf>,
}

impl Blacklist {
    pub async fn new(project_directory: &Path, manifest_path: &Path) -> Result<Self> {
        let canonical_directory = canonicalize_if_exists(project_directory)
            .await?
            .unwrap_or_else(|| project_directory.to_owned());

        let project_files = [
            manifest_path.to_owned(),
            lockfile_path(manifest_path),
            state_path(manifest_path),
        ]
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| canonical_directory.join(name))
        .collect();

        Ok(Self {
            project_directory: project_directory.to_owned(),
            project_files,
        })
    }

    pub async fn check(&self, target: &InstalledTarget) -> Result<()> {
        let root = self.project_directory.join(&target.root);
        let canonical_root = canonicalize_if_exists(&root).await?;

        let blacklisted = target.files.iter().find(|file| {
            let in_blacklisted_directory = target
                .root
                .components()
                .chain(file.path.as_path().components())
                .any(is_blacklisted_directory);
            let over_project_file = canonical_root
                .as_ref()
                .is_some_and(|root| self.project_files.contains(&root.join(&file.path)));

            in_blacklisted_directory || over_project_file
        });

        match blacklisted {
            Some(file) => Err(BlacklistedPath {
                target: target.name.clone(),
                path: path_clean::clean(target.root.join(&file.path)),
            }
            .into()),
            None => Ok(()),
        }
    }
}

fn is_blacklisted_directory(component: Component) -> bool {
    BLACKLISTED_DIRECTORIES
        .iter()
        .any(|name| component.as_os_str() == OsStr::new(name))
}
