use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::de::DeserializeOwned;
use zip::{result::ZipError, ZipArchive};

use crate::neoforge::installer::{
    NeoForgeInstallProfile, NeoForgeInstaller, NeoForgeInstallerError, NeoForgeVersionJson,
};

const INSTALL_PROFILE_ENTRY: &str = "install_profile.json";

impl NeoForgeInstaller {
    pub async fn read(path: &Path) -> Result<Self, NeoForgeInstallerError> {
        let path = path.to_owned();

        tokio::task::spawn_blocking(move || read_installer(&path))
            .await
            .expect("reading an installer should not panic")
    }
}

fn read_installer(path: &Path) -> Result<NeoForgeInstaller, NeoForgeInstallerError> {
    let file = File::open(path).map_err(|source| NeoForgeInstallerError::Open {
        path: path.to_owned(),
        source,
    })?;
    let mut archive = ZipArchive::new(file).map_err(|source| NeoForgeInstallerError::Zip {
        path: path.to_owned(),
        source,
    })?;
    let profile: NeoForgeInstallProfile = read_json(&mut archive, path, INSTALL_PROFILE_ENTRY)?;
    let version: NeoForgeVersionJson =
        read_json(&mut archive, path, profile.json.trim_start_matches('/'))?;

    Ok(NeoForgeInstaller { profile, version })
}

fn read_json<T: DeserializeOwned>(
    archive: &mut ZipArchive<File>,
    path: &Path,
    entry: &str,
) -> Result<T, NeoForgeInstallerError> {
    let missing = || NeoForgeInstallerError::MissingEntry {
        path: path.to_owned(),
        entry: entry.to_owned(),
    };
    let mut file = archive.by_name(entry).map_err(|error| match error {
        ZipError::FileNotFound => missing(),
        source => NeoForgeInstallerError::Zip {
            path: path.to_owned(),
            source,
        },
    })?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|source| NeoForgeInstallerError::Open {
            path: PathBuf::from(path),
            source,
        })?;

    serde_json::from_slice(&bytes).map_err(|source| NeoForgeInstallerError::Json {
        path: path.to_owned(),
        entry: entry.to_owned(),
        source,
    })
}
