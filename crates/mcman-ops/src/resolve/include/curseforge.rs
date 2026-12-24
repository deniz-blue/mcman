use std::collections::HashMap;

use mcman_api::curseforge::{CurseForgeClient, CurseForgeFile};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::package::source::{curseforge::CurseForgeOrigin, download::Download};
use mcman_modpack::packwiz::PackwizCurseForgeMetafile;

use crate::{
    context::AppContext,
    resolve::{include::IncludedDownload, ProviderError},
};

pub(super) struct CurseForgeEntry {
    pub metafile_path: RelativePath,
    pub metafile: PackwizCurseForgeMetafile,
}

pub(super) async fn downloads_from_curseforge(
    ctx: &AppContext,
    entries: Vec<CurseForgeEntry>,
) -> Result<Vec<IncludedDownload>, ProviderError> {
    let Some(first) = entries.first() else {
        return Ok(Vec::new());
    };
    let api_key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
        ProviderError::NoCurseForgeKey {
            name: first.metafile.name.clone(),
        }
    })?;
    let client =
        CurseForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.curseforge, api_key);

    let ids: Vec<u64> = entries
        .iter()
        .map(|entry| entry.metafile.file_id())
        .collect();
    let files: HashMap<u64, CurseForgeFile> = client
        .files_by_id(&ids)
        .await?
        .into_iter()
        .map(|file| (file.id, file))
        .collect();

    entries
        .into_iter()
        .map(|entry| download_of(entry, &files))
        .collect()
}

fn download_of(
    entry: CurseForgeEntry,
    files: &HashMap<u64, CurseForgeFile>,
) -> Result<IncludedDownload, ProviderError> {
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
    let url = file
        .download_url
        .clone()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| ProviderError::CurseForgeDownloadNotAllowed {
            name: metafile.name.clone(),
        })?;
    let checksums = match metafile.checksums() {
        Some(checksums) => checksums,
        None => sha1_of(file, &metafile.name)?,
    };

    Ok(IncludedDownload {
        download: Download {
            url,
            path: metafile.file_path(&metafile_path),
            checksums,
            size: Some(file.file_length),
            modrinth: None,
            curseforge: Some(CurseForgeOrigin {
                project_id: metafile.update.curseforge.project_id,
                project_title: None,
                file_id: metafile.update.curseforge.file_id,
            }),
        },
        side: metafile.side,
    })
}

pub(super) fn sha1_of(file: &CurseForgeFile, name: &str) -> Result<Checksums, ProviderError> {
    let sha1 = file.sha1().ok_or_else(|| ProviderError::NoUsableChecksum {
        name: name.to_owned(),
    })?;

    Ok(Checksums::new(ChecksumAlgorithm::Sha1, sha1.to_owned())?)
}
