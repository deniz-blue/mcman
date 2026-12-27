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
use mcman_modpack::packwiz::{INDEX_TOML, PACK_TOML};
use miette::{bail, Context, IntoDiagnostic, Result};

use crate::editing::{
    instance::open_instance,
    lock::{locked_versions, LockedVersions},
    modpack_files::{read_archive, read_folder, ModpackKind},
};

const MANIFEST_NAME: &str = "mcman.kdl";
const INSTANCE_CONFIG: &str = "instance.cfg";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackFile {
    Manifest(PathBuf),
    Packwiz(PathBuf),
    Unpacked(ModpackKind, PathBuf),
    Archive(ModpackKind, PathBuf),
    Instance(PathBuf),
}

impl PackFile {
    pub fn path(&self) -> &Path {
        match self {
            Self::Manifest(path)
            | Self::Packwiz(path)
            | Self::Unpacked(_, path)
            | Self::Archive(_, path)
            | Self::Instance(path) => path,
        }
    }

    pub fn archive(&self) -> Option<&Path> {
        match self {
            Self::Archive(_, path) => Some(path),
            Self::Manifest(_) | Self::Packwiz(_) | Self::Unpacked(..) | Self::Instance(_) => None,
        }
    }

    pub fn contents_root(&self) -> &Path {
        self.archive().unwrap_or_else(|| folder_of(self.path()))
    }

    pub fn format_name(&self) -> &'static str {
        match self {
            Self::Manifest(_) => "mcman",
            Self::Packwiz(_) => "packwiz",
            Self::Unpacked(kind, _) | Self::Archive(kind, _) => kind.format().type_name(),
            Self::Instance(_) => "instance",
        }
    }
}

pub struct OpenPack {
    pub file: PackFile,
    pub document: Box<dyn PackDocument>,
    pub locked: LockedVersions,
}

pub const PACKS_THAT_OPEN: &str = "mcman.kdl, packwiz's pack.toml, packweave's modpack.json, \
    an mrpack, a CurseForge zip, a folder holding one of those, or a Prism or MultiMC instance";

pub fn pack_at(path: &Path) -> Option<PackFile> {
    if path.is_dir() {
        let manifest = path.join(MANIFEST_NAME);
        let pack = path.join(PACK_TOML);

        return match (manifest.is_file(), pack.is_file()) {
            (true, _) => Some(PackFile::Manifest(manifest)),
            (false, true) => Some(PackFile::Packwiz(pack)),
            (false, false) => ModpackKind::in_folder(path)
                .map(|(kind, manifest)| PackFile::Unpacked(kind, manifest))
                .or_else(|| {
                    let config = path.join(INSTANCE_CONFIG);

                    config.is_file().then_some(PackFile::Instance(config))
                }),
        };
    }

    let name = path.file_name()?.to_str()?;

    match () {
        _ if !path.is_file() => None,
        _ if name.ends_with(".kdl") => Some(PackFile::Manifest(path.to_owned())),
        _ if name == PACK_TOML => Some(PackFile::Packwiz(path.to_owned())),
        _ if name == INSTANCE_CONFIG => Some(PackFile::Instance(path.to_owned())),
        _ => ModpackKind::of_manifest_file(path)
            .map(|kind| PackFile::Unpacked(kind, path.to_owned()))
            .or_else(|| {
                ModpackKind::of_archive(path).map(|kind| PackFile::Archive(kind, path.to_owned()))
            }),
    }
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

pub(crate) fn folder_of(path: &Path) -> &Path {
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

    KdlPack::parse(path.to_owned(), name, text).into_diagnostic()
}

const PACKWIZ_IGNORE: &str = ".packwizignore";

fn packwiz_ignore(root: &Path) -> Result<PackwizIgnore> {
    let ignore_file = root.join(PACKWIZ_IGNORE);

    Ok(match ignore_file.is_file() {
        true => PackwizIgnore::new(&read(&ignore_file)?),
        false => PackwizIgnore::new(""),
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

    match is_text {
        true => Ok(FileContents::Text(read(on_disk)?)),
        false => {
            let bytes = std::fs::read(on_disk).into_diagnostic()?;

            Ok(FileContents::Digest(
                ChecksumAlgorithm::Sha256.digest(&bytes),
            ))
        }
    }
}
