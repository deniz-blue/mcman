use std::collections::HashMap;

use mcman_api::curseforge::CurseForgeFile;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource},
    lockfile::File,
};
use mcman_modpack::packwiz::PackwizCurseForgeMetafile;

use crate::{context::AppContext, error::ProviderError, include::on_side};

pub(super) struct CurseForgeEntry {
    pub metafile_path: RelativePath,
    pub metafile: PackwizCurseForgeMetafile,
}

pub(super) async fn files_from_curseforge(
    ctx: &AppContext,
    entries: &[CurseForgeEntry],
) -> Result<Vec<File>, ProviderError> {
    let Some(first) = entries.first() else {
        return Ok(Vec::new());
    };
    let client = ctx
        .curseforge()
        .ok_or_else(|| ProviderError::NoCurseForgeKey {
            name: first.metafile.name.clone(),
        })?;

    let ids: Vec<u64> = entries
        .iter()
        .map(|entry| entry.metafile.file_id())
        .collect();
    let files = client.files_by_id(&ids).await?;

    entries.iter().map(|entry| file_of(entry, &files)).collect()
}

fn file_of(
    entry: &CurseForgeEntry,
    files: &HashMap<u64, CurseForgeFile>,
) -> Result<File, ProviderError> {
    let CurseForgeEntry {
        metafile_path,
        metafile,
    } = entry;
    let file = files
        .get(&metafile.file_id())
        .ok_or_else(|| ProviderError::NotFound {
            kind: "CurseForge file for",
            name: metafile.name.clone(),
        })?;
    let checksums = match metafile.checksums() {
        Some(checksums) => checksums,
        None => sha1_of(file, &metafile.name)?,
    };

    Ok(File {
        url: file.download_url.clone().filter(|url| !url.is_empty()),
        checksums: Some(checksums),
        size: Some(file.file_length),
        addon: Some(AddonSource::CurseForge(CurseForgeAddon {
            project: metafile.update.curseforge.project_id.to_string(),
            version: Some(metafile.update.curseforge.file_id.to_string()),
            channel: None,
        })),
        meta: on_side(metafile.side),
        ..File::at(metafile.file_path(metafile_path))
    })
}

pub(super) fn sha1_of(file: &CurseForgeFile, name: &str) -> Result<Checksums, ProviderError> {
    let sha1 = file.sha1().ok_or_else(|| ProviderError::NoUsableChecksum {
        name: name.to_owned(),
    })?;

    Ok(Checksums::new(ChecksumAlgorithm::Sha1, sha1.to_owned())?)
}
