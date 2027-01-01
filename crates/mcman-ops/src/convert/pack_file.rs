use std::path::{Path, PathBuf};

use mcman_model::manifest::TargetType;
use mcman_modpack::{kind::ModpackKind, packwiz::PACK_TOML};

use crate::convert::PROJECT_MANIFEST;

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

    pub fn is_an_instance(&self) -> bool {
        matches!(self, Self::Instance(_))
    }

    pub fn contents_root(&self) -> &Path {
        self.archive().unwrap_or_else(|| folder_of(self.path()))
    }

    pub fn format_name(&self) -> &'static str {
        match self {
            Self::Manifest(_) => "mcman",
            Self::Packwiz(_) => "packwiz",
            Self::Unpacked(kind, _) | Self::Archive(kind, _) => {
                TargetType::from(kind.format()).type_name()
            }
            Self::Instance(_) => "instance",
        }
    }
}

pub const PACKS_THAT_OPEN: &str = "mcman.kdl, packwiz's pack.toml, packweave's modpack.json, \
    an mrpack, a CurseForge zip, a folder holding one of those, or a Prism or MultiMC instance";

pub fn pack_at(path: &Path) -> Option<PackFile> {
    if path.is_dir() {
        let manifest = path.join(PROJECT_MANIFEST);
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
        () if !path.is_file() => None,
        () if name.ends_with(".kdl") => Some(PackFile::Manifest(path.to_owned())),
        () if name == PACK_TOML => Some(PackFile::Packwiz(path.to_owned())),
        () if name == INSTANCE_CONFIG => Some(PackFile::Instance(path.to_owned())),
        () => ModpackKind::of_manifest_file(path)
            .map(|kind| PackFile::Unpacked(kind, path.to_owned()))
            .or_else(|| {
                ModpackKind::of_archive(path).map(|kind| PackFile::Archive(kind, path.to_owned()))
            }),
    }
}

pub fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}
