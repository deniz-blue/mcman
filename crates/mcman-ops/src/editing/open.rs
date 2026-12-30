use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use mcman_edit::{
    kdl::KdlPack,
    modpack::{CurseForgeDocument, MrpackDocument, PackweaveDocument},
    packwiz::{PackwizFolderPack, PackwizIgnore, METAFILE_SUFFIX},
    EditError, FileContents, PackDocument,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_modpack::{
    kind::ModpackKind,
    packwiz::{INDEX_TOML, PACK_TOML},
};
use miette::{bail, Context, IntoDiagnostic, Result};

use crate::{
    convert::pack_file::{folder_of, PackFile},
    editing::{
        instance::open_instance,
        lock::{locked_versions, LockedVersions},
        modpack_files::{read_archive, read_folder},
    },
};

pub struct OpenPack {
    pub file: PackFile,
    pub document: Box<dyn PackDocument>,
    pub locked: LockedVersions,
}

pub fn open_pack(file: PackFile) -> Result<OpenPack> {
    let document = open_document(&file)?;

    let locked = match &file {
        PackFile::Manifest(path) => locked_versions(path)
            .wrap_err_with(|| format!("could not read the lockfile of `{}`", path.display()))?,
        PackFile::Packwiz(_)
        | PackFile::Unpacked(..)
        | PackFile::Archive(..)
        | PackFile::Instance(_) => LockedVersions::default(),
    };

    Ok(OpenPack {
        file,
        document,
        locked,
    })
}

pub(super) fn open_document(file: &PackFile) -> Result<Box<dyn PackDocument>> {
    Ok(match file {
        PackFile::Manifest(path) => Box::new(open_manifest(path)?),
        PackFile::Packwiz(path) => Box::new(open_packwiz(path)?),
        PackFile::Unpacked(kind, path) => {
            let root = folder_of(path);

            open_modpack(*kind, root.to_owned(), read_folder(*kind, root)?)?
        }
        PackFile::Archive(kind, path) => {
            open_modpack(*kind, path.to_owned(), read_archive(*kind, path)?)?
        }
        PackFile::Instance(config) => Box::new(open_instance(config)?),
    })
}

fn open_modpack(
    kind: ModpackKind,
    root: PathBuf,
    files: BTreeMap<String, FileContents>,
) -> Result<Box<dyn PackDocument>> {
    let opened = || -> Result<Box<dyn PackDocument>, EditError> {
        Ok(match kind {
            ModpackKind::Mrpack => Box::new(MrpackDocument::new(root, files)?),
            ModpackKind::CurseForge => Box::new(CurseForgeDocument::new(root, files)?),
            ModpackKind::Packweave => Box::new(PackweaveDocument::new(root, files)?),
        })
    };

    opened().into_diagnostic()
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not read `{}`", path.display()))
}

fn open_manifest(path: &Path) -> Result<KdlPack> {
    let folder = folder_of(path).canonicalize().into_diagnostic()?;
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let text = read(path)?;

    KdlPack::parse(path.to_owned(), name, text).into_diagnostic()
}

const PACKWIZ_IGNORE: &str = ".packwizignore";

fn packwiz_ignore(root: &Path) -> Result<PackwizIgnore> {
    let ignore_file = root.join(PACKWIZ_IGNORE);

    Ok(if ignore_file.is_file() {
        PackwizIgnore::new(&read(&ignore_file)?)
    } else {
        PackwizIgnore::new("")
    })
}

pub(super) fn files_of_packwiz(root: &Path) -> Result<Vec<String>> {
    let mut files = BTreeMap::new();
    collect(root, "", &packwiz_ignore(root)?, &mut files)?;
    let mut names: Vec<String> = files.into_keys().collect();
    if root.join(PACKWIZ_IGNORE).is_file() && !names.iter().any(|name| name == PACKWIZ_IGNORE) {
        names.push(PACKWIZ_IGNORE.to_owned());
    }

    Ok(names)
}

fn open_packwiz(pack_toml: &Path) -> Result<PackwizFolderPack> {
    let root = folder_of(pack_toml).to_owned();
    let ignore = packwiz_ignore(&root)?;
    let mut files = BTreeMap::new();
    collect(&root, "", &ignore, &mut files)?;

    if !files.contains_key(INDEX_TOML) {
        bail!("`{}` has no `{INDEX_TOML}`", root.display());
    }

    PackwizFolderPack::new(root, ignore, files).into_diagnostic()
}

fn collect(
    root: &Path,
    prefix: &str,
    ignore: &PackwizIgnore,
    files: &mut BTreeMap<String, FileContents>,
) -> Result<()> {
    for entry in std::fs::read_dir(root.join(prefix)).into_diagnostic()? {
        let entry = entry.into_diagnostic()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{prefix}{name}");

        if entry.file_type().into_diagnostic()?.is_dir() {
            if !ignore.excludes_folder(&path) {
                collect(root, &format!("{path}/"), ignore, files)?;
            }
        } else if entry.path().is_file() && !ignore.excludes(&path) {
            files.insert(path.clone(), contents(&entry.path(), &path)?);
        }
    }

    Ok(())
}

fn contents(on_disk: &Path, path: &str) -> Result<FileContents> {
    let is_text = path == PACK_TOML || path == INDEX_TOML || path.ends_with(METAFILE_SUFFIX);

    if is_text {
        Ok(FileContents::Text(read(on_disk)?))
    } else {
        let bytes = std::fs::read(on_disk).into_diagnostic()?;

        Ok(FileContents::Digest(
            ChecksumAlgorithm::Sha256.digest(&bytes),
        ))
    }
}
