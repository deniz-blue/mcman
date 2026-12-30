use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use jiff::ZonedDateTime;
use mcman_io::{
    fs::{create_directory, create_parent, move_file, FsError},
    relative_path::RelativePath,
};
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    install, package_cache::object_file::ObjectFile, play::MODS, pull::folder::files_of_the_pack,
};
use mcman_mmc::Instance;

const ASKED_ABOUT: [&str; 2] = [MODS, "config"];
const NEVER_TOUCHED: [&str; 2] = ["resourcepacks", "shaderpacks"];
const BACKUPS: &str = "mcman-backups";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnFilesAnswer {
    Keep,
    Replace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnFiles {
    pub mods: Vec<RelativePath>,
    pub other: Vec<RelativePath>,
}

impl OwnFiles {
    pub(super) async fn find(game: &Path, pack: &[ObjectFile]) -> Result<Self> {
        let wanted: HashMap<&RelativePath, &ObjectKey> = pack
            .iter()
            .map(|file| (&file.path, &file.object.key))
            .collect();
        let folders: HashSet<&OsStr> = pack
            .iter()
            .filter_map(|file| top_folder(&file.path))
            .chain(ASKED_ABOUT.map(OsStr::new))
            .collect();
        let mut own = Self {
            mods: Vec::new(),
            other: Vec::new(),
        };

        for path in files_of_the_pack(game, Vec::new()).await? {
            let Some(top) = top_folder(&path) else {
                continue;
            };
            if !folders.contains(top) || NEVER_TOUCHED.iter().any(|folder| top == *folder) {
                continue;
            }
            if let Some(wanted) = wanted.get(&path) {
                if ObjectKey::of_file(&game.join(&path)).await? == **wanted {
                    continue;
                }
            }
            if top == MODS {
                own.mods.push(path);
            } else {
                own.other.push(path);
            }
        }

        Ok(own)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.mods.is_empty() && self.other.is_empty()
    }

    pub(super) fn contains(&self, path: &RelativePath) -> bool {
        self.mods.contains(path) || self.other.contains(path)
    }

    pub(super) async fn move_to_backup(&self, game: &Path, instance: &Instance) -> Result<PathBuf> {
        let backup = new_backup_folder(&instance.folder).await?;

        for path in self.mods.iter().chain(&self.other) {
            let destination = backup.join(path);
            create_parent(&destination).await?;
            move_file(&game.join(path), &destination).await?;
        }
        for entry in instance.index_entries_of_gone_mods(&self.mods)? {
            move_file(&game.join(&entry), &backup.join(&entry)).await?;
        }
        for path in self.mods.iter().chain(&self.other) {
            if let Some(folder) = path.as_path().parent() {
                install::prune(game, folder).await;
            }
        }

        Ok(backup)
    }
}

fn top_folder(path: &RelativePath) -> Option<&OsStr> {
    let mut parts = path.as_path().iter();
    let first = parts.next()?;

    parts.next().map(|_| first)
}

async fn new_backup_folder(instance: &Path) -> Result<PathBuf> {
    let backups = instance.join(BACKUPS);
    create_directory(&backups).await?;
    let now = ZonedDateTime::now()
        .strftime("%Y-%m-%d %H-%M-%S")
        .to_string();

    let mut number = 1;
    loop {
        let folder = match number {
            1 => backups.join(&now),
            number => backups.join(format!("{now} ({number})")),
        };
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(FsError::wrap("could not create", folder)(error).into()),
        }
    }
}
