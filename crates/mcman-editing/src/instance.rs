use std::{
    collections::BTreeMap,
    io::Cursor,
    path::{Path, PathBuf},
};

use mcman_edit::{
    instance::{InstalledJar, InstanceDocument, CONTENT_FOLDERS, DISABLED_SUFFIX},
    FileContents, PackHeader,
};
use mcman_io::{
    checksum::ChecksumAlgorithm,
    folder_or_zip::FILE_DIGEST,
    fs::{paths_in_if_exists, read},
};
use mcman_jar::JarMetadata;
use mcman_mmc::Instance;
use miette::{bail, IntoDiagnostic, Result};

use mcman_ops::convert::pack_file::folder_of;

const CONNECTED_TO_A_MODPACK: &str =
    "This instance is connected to a modpack. Are you sure you want to proceed?";

pub(super) fn instance_folder(instance_config: &Path) -> &Path {
    folder_of(instance_config)
}

pub(super) fn open_instance(instance_config: &Path) -> Result<InstanceDocument> {
    let root = instance_folder(instance_config);
    let instance = Instance::read(root).into_diagnostic()?;
    let game = instance.game_folder();
    let game_name = game
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut files = BTreeMap::new();
    let mut installed = BTreeMap::new();
    for content_folder in CONTENT_FOLDERS {
        for (name, path) in archives_in(&game.join(content_folder))? {
            let bytes = read(&path)?;
            let key = format!("{game_name}/{content_folder}/{name}");
            files.insert(
                key.clone(),
                FileContents::Digest(FILE_DIGEST.digest(&bytes)),
            );
            installed.insert(key, installed_jar(&name, &bytes));
        }
        for entry in instance.index_of(content_folder).into_diagnostic()? {
            let text = String::from_utf8(read(&game.join(&entry.path))?).into_diagnostic()?;
            let key = format!("{game_name}/{}", entry.path.display());
            files.insert(key, FileContents::Text(text));
        }
    }

    let mut versions = BTreeMap::new();
    if let Some(minecraft) = &instance.minecraft {
        versions.insert("minecraft".to_owned(), minecraft.clone());
    }
    if let Some(loader) = &instance.loader {
        let name = loader.loader.title().to_lowercase();
        versions.insert(name, loader.version.clone());
    }
    let header = PackHeader::of_versions(instance.name.clone(), &versions);
    let warning = instance
        .updates_from_a_pack()
        .into_diagnostic()?
        .then_some(CONNECTED_TO_A_MODPACK);

    let document = InstanceDocument::new(root.to_owned(), header, game_name, files, installed);

    Ok(document.with_warning(warning))
}

pub(super) fn check_game_is_closed(instance_config: &Path) -> Result<()> {
    let instance = Instance::read(instance_folder(instance_config)).into_diagnostic()?;
    if instance.running_game().into_diagnostic()?.is_some() {
        bail!(
            "`{}` is running: close the game before saving",
            instance.name
        );
    }

    Ok(())
}

fn archives_in(folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    Ok(paths_in_if_exists(folder)?
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let enabled = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(&name);
            let is_an_archive = enabled.ends_with(".jar") || enabled.ends_with(".zip");

            (is_an_archive && path.is_file()).then_some((name, path))
        })
        .collect())
}

fn installed_jar(name: &str, bytes: &[u8]) -> InstalledJar {
    let enabled = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name);
    let declared = enabled
        .ends_with(".jar")
        .then(|| JarMetadata::read(Cursor::new(bytes)).ok())
        .flatten()
        .and_then(|metadata| metadata.mods().next().cloned());

    InstalledJar {
        sha512: ChecksumAlgorithm::Sha512.digest(bytes),
        name: declared.as_ref().and_then(|declared| declared.name.clone()),
        version: declared.and_then(|declared| declared.version),
    }
}
