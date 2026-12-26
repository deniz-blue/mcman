use std::{
    fs::File,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use mcman_io::fs::{entries_in, files_under, GIT_DIRECTORY};
use miette::{IntoDiagnostic, Result};
use serde_json::Value;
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
    let mut jar = ZipArchive::new(contents).ok()?;
    let mut read = |name: &str| {
        let mut text = String::new();
        jar.by_name(name)
            .ok()?
            .take(PREVIEWED_BYTES)
            .read_to_string(&mut text)
            .ok()?;

        Some(text)
    };

    let found = read("META-INF/neoforge.mods.toml")
        .or_else(|| read("META-INF/mods.toml"))
        .and_then(|text| forge_mod(&text))
        .or_else(|| fabric_mod(&read("fabric.mod.json")?))
        .or_else(|| plugin(&read("paper-plugin.yml").or_else(|| read("plugin.yml"))?))?;
    let (loader, name, version) = found;
    let version = match version.starts_with("${") {
        true => read("META-INF/MANIFEST.MF")
            .and_then(|manifest| {
                value_after(&manifest, "Implementation-Version:").map(str::to_owned)
            })
            .unwrap_or_default(),
        false => version,
    };

    Some(
        [
            ("name", name),
            ("version", version),
            ("for", loader.to_owned()),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect(),
    )
}

type Described = (&'static str, String, String);

fn forge_mod(text: &str) -> Option<Described> {
    let table: toml::Table = text.parse().ok()?;
    let first = table.get("mods")?.as_array()?.first()?;
    let of = |key: &str| {
        first
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };

    Some(("Forge or NeoForge", of("displayName"), of("version")))
}

fn fabric_mod(text: &str) -> Option<Described> {
    let json: Value = serde_json::from_str(text).ok()?;
    let of = |key: &str| json[key].as_str().unwrap_or_default().to_owned();

    Some(("Fabric", of("name"), of("version")))
}

fn value_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .map(|value| value.trim().trim_matches(['"', '\'']))
}

fn plugin(text: &str) -> Option<Described> {
    let of = |key: &str| value_after(text, key).unwrap_or_default().to_owned();

    Some(("Bukkit plugin", of("name:"), of("version:")))
}
