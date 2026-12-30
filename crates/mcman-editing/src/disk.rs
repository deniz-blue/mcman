use std::{
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use mcman_io::{
    folder_or_zip::FolderOrZip,
    fs::{files_under, paths_in, GIT_DIRECTORY},
};
use mcman_jar::{JarMetadata, Loader};
use miette::{IntoDiagnostic, Result};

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

pub fn list_folder(folder: &Path) -> Result<Vec<DiskItem>> {
    let mut items: Vec<DiskItem> = paths_in(folder)?
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name().filter(|name| *name != GIT_DIRECTORY)?;

            Some(DiskItem {
                name: name.to_string_lossy().into_owned(),
                is_folder: path.is_dir(),
                size: std::fs::metadata(&path).map_or(0, |found| found.len()),
                path,
            })
        })
        .collect();
    items.sort_by_cached_key(|item| (!item.is_folder, item.name.to_lowercase()));

    Ok(items)
}

pub fn count_files(folder: &Path) -> Result<usize> {
    Ok(files_under(folder, &[GIT_DIRECTORY])?.len())
}

pub fn preview_file(path: &Path) -> Result<FilePreview> {
    let is_a_jar = path.extension().is_some_and(|extension| extension == "jar");
    let holder = path
        .ancestors()
        .skip(1)
        .find(|ancestor| ancestor.exists())
        .unwrap_or(path);
    let inside = path.strip_prefix(holder).into_diagnostic()?;

    let mut holder = FolderOrZip::open(holder)?;
    let (size, contents) = holder.entry(&inside.to_string_lossy())?;
    let read = if is_a_jar { size } else { PREVIEWED_BYTES };
    let mut bytes = Vec::new();
    contents
        .take(read)
        .read_to_end(&mut bytes)
        .into_diagnostic()?;

    preview(Cursor::new(bytes), is_a_jar, size)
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

    Ok(if start.contains(&0) {
        FilePreview::Binary { size }
    } else {
        FilePreview::Text {
            text: String::from_utf8_lossy(&start).into_owned(),
            is_cut: size > PREVIEWED_BYTES,
        }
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
