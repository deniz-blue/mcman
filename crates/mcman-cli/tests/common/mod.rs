#![allow(dead_code)]

use std::{
    path::Path,
    process::{Command, Output},
};

use tempfile::TempDir;

pub fn mcman(directory: &Path, arguments: impl FnOnce(&mut Command)) -> Output {
    let store = TempDir::new().expect("a temp dir");

    mcman_with_store(directory, store.path(), arguments)
}

pub fn mcman_with_store(
    directory: &Path,
    store: &Path,
    arguments: impl FnOnce(&mut Command),
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mcman"));
    command
        .current_dir(directory)
        .env_remove("CURSEFORGE_API_KEY")
        .env_remove("GITHUB_TOKEN")
        .env_remove("FTP_PASSWORD")
        .env_remove("FTP_CERTIFICATE_SHA256")
        .env_remove("MODRINTH_TOKEN")
        .env_remove("CURSEFORGE_UPLOAD_TOKEN")
        .env("XDG_CONFIG_HOME", store)
        .arg("--store")
        .arg(store);
    arguments(&mut command);

    command.output().expect("mcman runs")
}
