use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use ignore::{
    gitignore::{Gitignore, GitignoreBuilder},
    WalkBuilder,
};
use mcman_io::relative_path::RelativePath;
use miette::{miette, IntoDiagnostic, Result, WrapErr};

const ADDON_FOLDERS: [&str; 5] = [
    "mods",
    "plugins",
    "resourcepacks",
    "shaderpacks",
    "datapacks",
];
const DATAPACKS: &str = "datapacks";

const MADE_BY_PLAYING: &[&str] = &[
    ".git/",
    "/saves/",
    "/logs/",
    "/crash-reports/",
    "/screenshots/",
    "/replay_recordings/",
    "/backups/",
    "cache/",
    "*-cache/",
    ".cache/",
    "/.replay_cache/",
    "/downloads/",
    "/server-resource-packs/",
    "/debug/",
    "/libraries/",
    "/versions/",
    "/.mixin.out/",
    "/.fabric/",
    "natives/",
    "/mods/.index/",
    "/mods/.connector/",
    "/journeymap/data/",
    "/XaeroWaypoints/",
    "/XaeroWorldMap/",
    "/xaero/",
    "/dynmap/web/",
    "/bluemap/web/",
    "*.log",
    "*.log.gz",
    "*.tmp",
    "*.bak",
    "*.disabled",
    "*.lck",
    "session.lock",
    "usercache.json",
    "usernamecache.json",
    "/command_history.txt",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
];

pub fn addon_folder(file: &RelativePath) -> Option<RelativePath> {
    let folder = file.parent()?;
    let parts: Vec<&str> = file
        .as_path()
        .iter()
        .filter_map(|part| part.to_str())
        .collect();
    let (name, extension) = file.file_name()?.rsplit_once('.')?;
    let is_addon = match parts.as_slice() {
        [folder, _] if matches!(*folder, "mods" | "plugins") => extension == "jar",
        [folder, _] if ADDON_FOLDERS.contains(folder) => matches!(extension, "jar" | "zip"),
        [_, DATAPACKS, _] => matches!(extension, "jar" | "zip"),
        _ => false,
    };

    (is_addon && !name.is_empty()).then_some(folder)
}

pub fn listed_under(file: &RelativePath) -> RelativePath {
    let parts: Vec<&str> = file
        .as_path()
        .iter()
        .filter_map(|part| part.to_str())
        .collect();
    let depth = match parts.as_slice() {
        [_] => 0,
        [first, _, _, ..] if ADDON_FOLDERS.contains(first) => 2,
        _ => 1,
    };

    RelativePath::parse(&parts[..depth].join("/")).unwrap_or_default()
}

pub async fn files_of_the_pack(folder: &Path, excluded: Vec<PathBuf>) -> Result<Vec<RelativePath>> {
    let folder = folder.to_owned();

    tokio::task::spawn_blocking(move || walk(&folder, excluded))
        .await
        .into_diagnostic()?
}

fn walk(folder: &Path, excluded: Vec<PathBuf>) -> Result<Vec<RelativePath>> {
    let made_by_playing = made_by_playing()?;
    let root = folder.to_path_buf();
    let walker = WalkBuilder::new(&folder)
        .standard_filters(false)
        .follow_links(true)
        .filter_entry(move |entry| {
            if entry.depth() == 0 {
                return true;
            }
            let path = entry.path();
            let inside = path.strip_prefix(&root).unwrap_or(path);
            let is_folder = entry.file_type().is_some_and(|kind| kind.is_dir());
            let is_save_data = entry.depth() > 1
                && path
                    .parent()
                    .is_some_and(|parent| parent.join("level.dat").is_file())
                && !(is_folder && entry.file_name() == DATAPACKS);

            !is_save_data
                && !excluded.iter().any(|excluded| excluded == path)
                && !made_by_playing.matched(inside, is_folder).is_ignore()
        })
        .build();

    let mut files = Vec::new();
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error)
                if error
                    .io_error()
                    .is_some_and(|io| io.kind() == ErrorKind::NotFound) =>
            {
                continue;
            }
            Err(error) => {
                return Err(miette!("{error}"))
                    .wrap_err_with(|| format!("could not look through `{}`", folder.display()))
            }
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let inside = entry.path().strip_prefix(&folder).into_diagnostic()?;
        if let Some(inside) = inside.to_str() {
            files.push(RelativePath::parse(inside)?);
        }
    }
    files.sort();

    Ok(files)
}

fn made_by_playing() -> Result<Gitignore> {
    let mut builder = GitignoreBuilder::new("");
    for pattern in MADE_BY_PLAYING {
        builder.add_line(None, pattern).into_diagnostic()?;
    }

    builder.build().into_diagnostic()
}
