use std::path::Path;

use mcman_edit::{
    kdl::KdlPack,
    modpack::{CurseForgeDocument, MrpackDocument, PackweaveDocument},
    packwiz::{PackwizFolderPack, PackwizIgnore, METAFILE_SUFFIX},
    EditError, PackDocument,
};
use mcman_io::{
    folder_or_zip::FolderOrZip,
    fs::{files_found_by, read, slashed_name},
};
use mcman_modpack::{
    kind::ModpackKind,
    packwiz::{INDEX_TOML, PACK_TOML},
};
use miette::{bail, Context, IntoDiagnostic, Result};
use walkdir::WalkDir;

use crate::{
    instance::open_instance,
    lock::{locked_versions, LockedVersions},
    modpack_files::{read_files, read_pack},
};
use mcman_ops::convert::pack_file::{folder_of, PackFile};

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
        PackFile::Unpacked(kind, path) => open_modpack(*kind, folder_of(path))?,
        PackFile::Archive(kind, path) => open_modpack(*kind, path)?,
        PackFile::Instance(config) => Box::new(open_instance(config)?),
    })
}

fn open_modpack(kind: ModpackKind, path: &Path) -> Result<Box<dyn PackDocument>> {
    let (root, files) = (path.to_owned(), read_pack(kind, path)?);
    let opened = || -> Result<Box<dyn PackDocument>, EditError> {
        Ok(match kind {
            ModpackKind::Mrpack => Box::new(MrpackDocument::new(root, files)?),
            ModpackKind::CurseForge => Box::new(CurseForgeDocument::new(root, files)?),
            ModpackKind::Packweave => Box::new(PackweaveDocument::new(root, files)?),
        })
    };

    opened().into_diagnostic()
}

fn open_manifest(path: &Path) -> Result<KdlPack> {
    let folder = folder_of(path).canonicalize().into_diagnostic()?;
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let text = read_text(path)?;

    Ok(KdlPack::new(path.to_owned(), name, text))
}

fn read_text(path: &Path) -> Result<String> {
    String::from_utf8(read(path)?).into_diagnostic()
}

const PACKWIZ_IGNORE: &str = ".packwizignore";

fn packwiz_ignore(root: &Path) -> Result<PackwizIgnore> {
    let ignore_file = root.join(PACKWIZ_IGNORE);

    Ok(if ignore_file.is_file() {
        let bytes = FolderOrZip::Folder(root.to_owned()).read(PACKWIZ_IGNORE)?;

        PackwizIgnore::new(&String::from_utf8(bytes).into_diagnostic()?)
    } else {
        PackwizIgnore::new("")
    })
}

pub(super) fn files_of_packwiz(root: &Path) -> Result<Vec<String>> {
    let mut names = packwiz_names(root, &packwiz_ignore(root)?)?;
    if root.join(PACKWIZ_IGNORE).is_file() && !names.iter().any(|name| name == PACKWIZ_IGNORE) {
        names.push(PACKWIZ_IGNORE.to_owned());
    }

    Ok(names)
}

fn open_packwiz(pack_toml: &Path) -> Result<PackwizFolderPack> {
    let root = folder_of(pack_toml).to_owned();
    let ignore = packwiz_ignore(&root)?;
    let names = packwiz_names(&root, &ignore)?;
    let files = read_files(&mut FolderOrZip::Folder(root.clone()), names, |name| {
        name == PACK_TOML || name == INDEX_TOML || name.ends_with(METAFILE_SUFFIX)
    })?;

    if !files.contains_key(INDEX_TOML) {
        bail!("`{}` has no `{INDEX_TOML}`", root.display());
    }

    PackwizFolderPack::new(root, ignore, files).into_diagnostic()
}

fn packwiz_names(root: &Path, ignore: &PackwizIgnore) -> Result<Vec<String>> {
    let files = files_found_by(WalkDir::new(root), |entry| {
        !(entry.file_type().is_dir() && ignore.excludes_folder(&slashed_name(root, entry.path())))
    })?;

    Ok(files
        .iter()
        .map(|file| slashed_name(root, file))
        .filter(|name| !ignore.excludes(name))
        .collect())
}
