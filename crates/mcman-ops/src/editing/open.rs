use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use mcman_edit::{
    kdl::KdlPack,
    packwiz::{PackwizContents, PackwizFolderPack, PackwizIgnore, METAFILE_SUFFIX},
    PackDocument,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlRead;
use mcman_model::manifest::Manifest;
use mcman_modpack::packwiz::{INDEX_TOML, PACK_TOML};
use miette::{bail, Context, IntoDiagnostic, Result};

use crate::editing::lock::{locked_versions, LockedVersions};

const MANIFEST_NAME: &str = "mcman.kdl";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackFile {
    Manifest(PathBuf),
    Packwiz(PathBuf),
}

pub struct OpenPack {
    pub file: PackFile,
    pub document: Box<dyn PackDocument>,
    pub locked: LockedVersions,
}

pub fn pack_at(path: &Path) -> Option<PackFile> {
    if path.is_dir() {
        let manifest = path.join(MANIFEST_NAME);
        let pack = path.join(PACK_TOML);

        return match (manifest.is_file(), pack.is_file()) {
            (true, _) => Some(PackFile::Manifest(manifest)),
            (false, true) => Some(PackFile::Packwiz(pack)),
            (false, false) => None,
        };
    }

    let name = path.file_name()?.to_str()?;

    match () {
        _ if !path.is_file() => None,
        _ if name.ends_with(".kdl") => Some(PackFile::Manifest(path.to_owned())),
        _ if name == PACK_TOML => Some(PackFile::Packwiz(path.to_owned())),
        _ => None,
    }
}

pub fn open_pack(file: PackFile) -> Result<OpenPack> {
    let document = open_document(&file)?;

    let locked = match &file {
        PackFile::Manifest(path) => locked_versions(path)
            .wrap_err_with(|| format!("could not read the lockfile of `{}`", path.display()))?,
        PackFile::Packwiz(_) => LockedVersions::default(),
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
    })
}

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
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
    Manifest::parse_from_str(&path.to_string_lossy(), &text)?;

    KdlPack::parse(path.to_owned(), name, text).into_diagnostic()
}

fn open_packwiz(pack_toml: &Path) -> Result<PackwizFolderPack> {
    let root = folder_of(pack_toml).to_owned();
    let ignore_file = root.join(".packwizignore");
    let ignore = match ignore_file.is_file() {
        true => PackwizIgnore::new(&read(&ignore_file)?),
        false => PackwizIgnore::new(""),
    };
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
    files: &mut BTreeMap<String, PackwizContents>,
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

fn contents(on_disk: &Path, path: &str) -> Result<PackwizContents> {
    let is_text = path == PACK_TOML || path == INDEX_TOML || path.ends_with(METAFILE_SUFFIX);

    match is_text {
        true => Ok(PackwizContents::Text(read(on_disk)?)),
        false => {
            let bytes = std::fs::read(on_disk).into_diagnostic()?;

            Ok(PackwizContents::Sha256(
                ChecksumAlgorithm::Sha256.digest(&bytes),
            ))
        }
    }
}
