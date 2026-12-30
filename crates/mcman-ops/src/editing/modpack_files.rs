use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use mcman_edit::FileContents;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_modpack::kind::ModpackKind;
use miette::{Context, IntoDiagnostic, Result};
use zip::ZipArchive;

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
        let contents = if kind.reads_as_text(&name) {
            let mut text = String::new();
            archive
                .by_index(index)
                .into_diagnostic()?
                .read_to_string(&mut text)
                .into_diagnostic()
                .wrap_err_with(|| format!("could not read `{name}` in the pack"))?;

            FileContents::Text(text)
        } else {
            digest
        };
        files.insert(name, contents);
    }

    Ok(files)
}

pub(super) fn read_folder(
    kind: ModpackKind,
    folder: &Path,
) -> Result<BTreeMap<String, FileContents>> {
    let mut files = BTreeMap::new();

    for name in kind.files_of_unpacked(folder)? {
        let path = folder.join(&name);
        let bytes = std::fs::read(&path)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not read `{}`", path.display()))?;
        let contents = if kind.reads_as_text(&name) {
            FileContents::Text(String::from_utf8(bytes).into_diagnostic()?)
        } else {
            digest_of_file(&bytes)
        };
        files.insert(name, contents);
    }

    Ok(files)
}
