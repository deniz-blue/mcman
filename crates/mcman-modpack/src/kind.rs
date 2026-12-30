use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
};

use mcman_model::manifest::PackFormat;
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};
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
        let mut archive = ZipArchive::new(reader).ok()?;

        PREFERENCE.into_iter().find(|kind| {
            let mut bytes = Vec::new();
            let read = archive
                .by_name(kind.manifest_name())
                .ok()
                .and_then(|mut entry| entry.read_to_end(&mut bytes).ok());

            read.is_some() && kind.is_the_manifest(&bytes)
        })
    }

    pub fn files_of_unpacked(self, folder: &Path) -> Result<Vec<String>> {
        let mut names = BTreeSet::from([self.manifest_name().to_owned()]);
        let folders: Vec<String> = match self {
            Self::Mrpack => [Side::Both, Side::Client, Side::Server]
                .map(|side| override_directory(side).to_owned())
                .to_vec(),
            Self::CurseForge => {
                let bytes = std::fs::read(folder.join(MANIFEST_NAME)).into_diagnostic()?;
                let manifest: CurseForgeManifest =
                    serde_json::from_slice(&bytes).into_diagnostic()?;

                vec![manifest.overrides.trim_end_matches('/').to_owned()]
            }
            Self::Packweave => {
                names.insert(INDEX_JSON.to_owned());
                for entry in std::fs::read_dir(folder).into_diagnostic()? {
                    let name = entry.into_diagnostic()?.file_name();
                    let name = name.to_string_lossy();
                    if name.to_lowercase().ends_with(".md") {
                        names.insert(name.into_owned());
                    }
                }

                vec![CONTENT_FOLDER.to_owned(), OVERRIDES_FOLDER.to_owned()]
            }
        };
        for inside in folders {
            names.extend(names_under(folder, &inside)?);
        }

        Ok(names.into_iter().collect())
    }
}

fn names_under(root: &Path, inside: &str) -> Result<Vec<String>> {
    let folder = root.join(inside);
    if inside.split('/').any(|part| part == "..") || !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();

    for entry in std::fs::read_dir(&folder).into_diagnostic()? {
        let entry = entry.into_diagnostic()?;
        let name = format!("{inside}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().into_diagnostic()?.is_dir() {
            names.extend(names_under(root, &name)?);
        } else if entry.path().is_file() {
            names.push(name);
        }
    }

    Ok(names)
}
