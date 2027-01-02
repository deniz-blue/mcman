use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
};

use mcman_io::{
    folder_or_zip::FolderOrZip,
    fs::{files_found_by, path_inside, paths_in, slashed_name, FsError},
    relative_path::RelativePath,
};
use mcman_model::manifest::PackFormat;
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::{
    curseforge::{CurseForgeManifest, CurseForgeManifestType, MANIFEST_NAME},
    mrpack::{override_directory, INDEX_NAME},
    packweave::{
        PackweaveContentType, PackweaveManifest, CONTENT_FOLDER, INDEX_JSON, MODPACK_JSON,
        OVERRIDES_FOLDER,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModpackKind {
    Packweave,
    Mrpack,
    CurseForge,
}

const PREFERENCE: [ModpackKind; 3] = [
    ModpackKind::Packweave,
    ModpackKind::Mrpack,
    ModpackKind::CurseForge,
];

impl ModpackKind {
    pub fn format(self) -> PackFormat {
        match self {
            Self::Packweave => PackFormat::Packweave,
            Self::Mrpack => PackFormat::Mrpack,
            Self::CurseForge => PackFormat::CurseForge,
        }
    }

    pub fn manifest_name(self) -> &'static str {
        match self {
            Self::Packweave => MODPACK_JSON,
            Self::Mrpack => INDEX_NAME,
            Self::CurseForge => MANIFEST_NAME,
        }
    }

    fn is_the_manifest(self, bytes: &[u8]) -> bool {
        match self {
            Self::Packweave => serde_json::from_slice::<PackweaveManifest>(bytes).is_ok(),
            Self::Mrpack => true,
            Self::CurseForge => {
                serde_json::from_slice::<CurseForgeManifest>(bytes).is_ok_and(|manifest| {
                    manifest.manifest_type == CurseForgeManifestType::MinecraftModpack
                })
            }
        }
    }

    pub fn reads_as_text(self, name: &str) -> bool {
        match self {
            Self::Packweave => {
                name == MODPACK_JSON
                    || name == INDEX_JSON
                    || PackweaveContentType::of_content_file(name).is_some()
            }
            Self::Mrpack | Self::CurseForge => name == self.manifest_name(),
        }
    }

    pub fn of_manifest_file(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let kind = PREFERENCE
            .into_iter()
            .find(|kind| kind.manifest_name() == name)?;

        kind.is_the_manifest(&std::fs::read(path).ok()?)
            .then_some(kind)
    }

    pub fn in_folder(folder: &Path) -> Option<(Self, PathBuf)> {
        PREFERENCE.into_iter().find_map(|kind| {
            let manifest = folder.join(kind.manifest_name());

            (Self::of_manifest_file(&manifest)? == kind).then_some((kind, manifest))
        })
    }

    pub fn of_archive(path: &Path) -> Option<Self> {
        Self::of_zip(File::open(path).ok()?)
    }

    pub fn of_zip(reader: impl Read + Seek) -> Option<Self> {
        Self::all_in_zip(reader)?.first().copied()
    }

    pub fn all_in_zip(reader: impl Read + Seek) -> Option<Vec<Self>> {
        let mut archive = ZipArchive::new(reader).ok()?;
        let found = PREFERENCE.into_iter().filter(|kind| {
            let mut bytes = Vec::new();
            let read = archive
                .by_name(kind.manifest_name())
                .ok()
                .and_then(|mut entry| entry.read_to_end(&mut bytes).ok());

            read.is_some() && kind.is_the_manifest(&bytes)
        });

        Some(found.collect())
    }

    pub fn files_of_unpacked(self, folder: &Path) -> Result<Vec<String>> {
        let mut names = BTreeSet::from([self.manifest_name().to_owned()]);
        let folders: Vec<String> = match self {
            Self::Mrpack => [Side::Both, Side::Client, Side::Server]
                .map(|side| override_directory(side).to_owned())
                .to_vec(),
            Self::CurseForge => {
                let bytes = FolderOrZip::Folder(folder.to_owned()).read(MANIFEST_NAME)?;
                let manifest: CurseForgeManifest =
                    serde_json::from_slice(&bytes).into_diagnostic()?;

                vec![RelativePath::parse(&manifest.overrides)?.to_string()]
            }
            Self::Packweave => {
                names.insert(INDEX_JSON.to_owned());
                for path in paths_in(folder)? {
                    let name = slashed_name(folder, &path);
                    if name.to_lowercase().ends_with(".md") {
                        names.insert(name);
                    }
                }

                vec![CONTENT_FOLDER.to_owned(), OVERRIDES_FOLDER.to_owned()]
            }
        };
        for inside in folders {
            let under = path_inside(folder, &inside)
                .map_err(FsError::wrap("could not read", folder.join(&inside)))?;
            if under.is_dir() {
                let files = files_found_by(WalkDir::new(under), |_| true)?;
                names.extend(files.iter().map(|file| slashed_name(folder, file)));
            }
        }

        Ok(names.into_iter().collect())
    }
}
