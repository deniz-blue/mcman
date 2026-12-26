use std::{
    fs::File,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use mcman_io::fs::{entries_in, files_under, GIT_DIRECTORY};
use mcman_jar::{JarMetadata, Loader};
use miette::{IntoDiagnostic, Result};
use zip::ZipArchive;

const PREVIEWED_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskItem {
    pub name: String,
    pub path: PathBuf,
    pub is_folder: bool,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilePreview {
    Text { text: String, is_cut: bool },
    Jar(Vec<(&'static str, String)>),
    Binary { size: u64 },
}

pub async fn list_folder(folder: &Path) -> Result<Vec<DiskItem>> {
    let mut items: Vec<DiskItem> = entries_in(folder, &[GIT_DIRECTORY])
        .await?
        .into_iter()
        .map(|listed| DiskItem {
            name: listed
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            is_folder: listed.is_directory,
            size: std::fs::metadata(&listed.path).map_or(0, |found| found.len()),
            path: listed.path,
        })
        .collect();
    items.sort_by_cached_key(|item| (!item.is_folder, item.name.to_lowercase()));

    Ok(items)
}

pub async fn count_files(folder: &Path) -> Result<usize> {
    Ok(files_under(folder, &[GIT_DIRECTORY]).await?.len())
}

pub fn preview_file(path: &Path) -> Result<FilePreview> {
    let is_a_jar = path.extension().is_some_and(|extension| extension == "jar");

    if let Some((archive, inside)) = in_an_archive(path) {
        let file = File::open(archive).into_diagnostic()?;
        let mut archive = ZipArchive::new(file).into_diagnostic()?;
        let entry = archive.by_name(&inside).into_diagnostic()?;
        let size = entry.size();
        let read = if is_a_jar { size } else { PREVIEWED_BYTES };
        let mut bytes = Vec::new();
        entry.take(read).read_to_end(&mut bytes).into_diagnostic()?;

        return preview(Cursor::new(bytes), is_a_jar, size);
    }
    let size = std::fs::metadata(path).into_diagnostic()?.len();

    preview(File::open(path).into_diagnostic()?, is_a_jar, size)
}

fn in_an_archive(path: &Path) -> Option<(&Path, String)> {
    let archive = path
        .ancestors()
        .skip(1)
        .find(|ancestor| ancestor.is_file())?;
    let inside = path.strip_prefix(archive).ok()?;

    Some((archive, inside.to_string_lossy().into_owned()))
}

fn preview(mut contents: impl Read + Seek, is_a_jar: bool, size: u64) -> Result<FilePreview> {
    if is_a_jar {
        if let Some(found) = jar_metadata(&mut contents) {
            return Ok(FilePreview::Jar(found));
        }
        contents.rewind().into_diagnostic()?;
    }
    let mut start = Vec::new();
    contents
        .take(PREVIEWED_BYTES)
        .read_to_end(&mut start)
        .into_diagnostic()?;

    Ok(match start.contains(&0) {
        true => FilePreview::Binary { size },
        false => FilePreview::Text {
            text: String::from_utf8_lossy(&start).into_owned(),
            is_cut: size > PREVIEWED_BYTES,
        },
    })
}

fn jar_metadata(contents: impl Read + Seek) -> Option<Vec<(&'static str, String)>> {
    let metadata = JarMetadata::read(contents).ok()?;
    let declared = metadata.mods().next()?;
    let version = declared.version.clone();
    let version = version.filter(|version| !version.starts_with("${"));
    let made_for = match declared.loader {
        Loader::Paper | Loader::Bukkit => "Bukkit plugin",
        Loader::BungeeCord => "BungeeCord plugin",
        Loader::Velocity => "Velocity plugin",
        Loader::Sponge => "Sponge plugin",
        Loader::NeoForge => "NeoForge",
        Loader::Forge => "Forge",
        Loader::Fabric => "Fabric",
        Loader::Quilt => "Quilt",
    };

    Some(
        [
            ("name", declared.name.clone()),
            ("version", version),
            ("for", Some(made_for.to_owned())),
        ]
        .into_iter()
        .filter_map(|(field, value)| Some((field, value?)))
        .filter(|(_, value)| !value.is_empty())
        .collect(),
    )
}
