use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
};

use mcman_edit::FileContents;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::manifest::PackFormat;
use mcman_modpack::{
    curseforge::{CurseForgeManifest, CurseForgeManifestType, MANIFEST_NAME},
    mrpack::{override_directory, INDEX_NAME},
    packweave::{
        PackweaveContentType, PackweaveManifest, CONTENT_FOLDER, INDEX_JSON, MODPACK_JSON,
        OVERRIDES_FOLDER,
    },
};
use mcman_types::Side;
use miette::{Context, IntoDiagnostic, Result};
use zip::ZipArchive;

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

    fn reads_as_text(self, name: &str) -> bool {
        match self {
            Self::Packweave => {
                name == MODPACK_JSON
                    || name == INDEX_JSON
                    || PackweaveContentType::of_content_file(name).is_some()
            }
            Self::Mrpack | Self::CurseForge => name == self.manifest_name(),
        }
    }

    pub(super) fn of_manifest_file(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let kind = PREFERENCE
            .into_iter()
            .find(|kind| kind.manifest_name() == name)?;

        kind.is_the_manifest(&std::fs::read(path).ok()?)
            .then_some(kind)
    }

    pub(super) fn in_folder(folder: &Path) -> Option<(Self, PathBuf)> {
        PREFERENCE.into_iter().find_map(|kind| {
            let manifest = folder.join(kind.manifest_name());

            (Self::of_manifest_file(&manifest)? == kind).then_some((kind, manifest))
        })
    }

    pub(crate) fn of_archive(path: &Path) -> Option<Self> {
        Self::of_zip(File::open(path).ok()?)
    }

    pub(crate) fn of_zip(reader: impl Read + Seek) -> Option<Self> {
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
}

pub(super) fn digest_in_archive(crc32: u32, size: u64) -> FileContents {
    FileContents::Digest(format!("crc32:{crc32:08x}:{size}"))
}

pub(super) fn digest_of_file(bytes: &[u8]) -> FileContents {
    FileContents::Digest(ChecksumAlgorithm::Sha256.digest(bytes))
}

pub(super) fn read_archive(
    kind: ModpackKind,
    path: &Path,
) -> Result<BTreeMap<String, FileContents>> {
    let unreadable = || format!("could not read `{}`", path.display());
    let file = File::open(path)
        .into_diagnostic()
        .wrap_err_with(unreadable)?;
    let mut archive = ZipArchive::new(file)
        .into_diagnostic()
        .wrap_err_with(unreadable)?;
    let mut files = BTreeMap::new();

    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .into_diagnostic()
            .wrap_err_with(unreadable)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_owned();
        let digest = digest_in_archive(entry.crc32(), entry.size());
        drop(entry);
        let contents = match kind.reads_as_text(&name) {
            false => digest,
            true => {
                let mut text = String::new();
                archive
                    .by_index(index)
                    .into_diagnostic()?
                    .read_to_string(&mut text)
                    .into_diagnostic()
                    .wrap_err_with(|| format!("could not read `{name}` in the pack"))?;

                FileContents::Text(text)
            }
        };
        files.insert(name, contents);
    }

    Ok(files)
}

pub(crate) fn files_of_unpacked(kind: ModpackKind, folder: &Path) -> Result<Vec<String>> {
    Ok(read_folder(kind, folder)?.into_keys().collect())
}

pub(super) fn read_folder(
    kind: ModpackKind,
    folder: &Path,
) -> Result<BTreeMap<String, FileContents>> {
    let mut files = BTreeMap::new();
    let mut add = |name: String| -> Result<()> {
        let path = folder.join(&name);
        let bytes = std::fs::read(&path)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not read `{}`", path.display()))?;
        let contents = match kind.reads_as_text(&name) {
            true => FileContents::Text(String::from_utf8(bytes).into_diagnostic()?),
            false => digest_of_file(&bytes),
        };
        files.insert(name, contents);

        Ok(())
    };
    add(kind.manifest_name().to_owned())?;
    let folders: Vec<String> = match kind {
        ModpackKind::Mrpack => [Side::Both, Side::Client, Side::Server]
            .map(|side| override_directory(side).to_owned())
            .to_vec(),
        ModpackKind::CurseForge => {
            let bytes = std::fs::read(folder.join(MANIFEST_NAME)).into_diagnostic()?;
            let manifest: CurseForgeManifest = serde_json::from_slice(&bytes).into_diagnostic()?;

            vec![manifest.overrides.trim_end_matches('/').to_owned()]
        }
        ModpackKind::Packweave => {
            add(INDEX_JSON.to_owned())?;
            for entry in std::fs::read_dir(folder).into_diagnostic()? {
                let name = entry.into_diagnostic()?.file_name();
                let name = name.to_string_lossy();
                if name.to_lowercase().ends_with(".md") {
                    add(name.into_owned())?;
                }
            }

            vec![CONTENT_FOLDER.to_owned(), OVERRIDES_FOLDER.to_owned()]
        }
    };
    for inside in folders {
        for name in names_under(folder, &inside)? {
            add(name)?;
        }
    }

    Ok(files)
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
