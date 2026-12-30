use std::collections::BTreeMap;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, PackageMeta},
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::{
            curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin, PinnedInput,
        },
        ResolvedPackage,
    },
};
use mcman_modpack::packweave::{
    PackweaveContent, PackweaveContentType, PackweaveError, PackweaveIndex, PackweaveIndexFile,
    PackweavePackReader, PackweaveProvider, PackweaveSource,
};
use mcman_output::Outcome;
use mcman_types::Side;

use crate::{
    context::CONCURRENCY,
    resolve::{
        addon::ResolveContext,
        concurrency::join_at_most,
        error::ProviderError,
        include::{fetch_pack, folder_of, IncludedDownload, NamedPack, ReadPack},
    },
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
    side: Side,
) -> Result<ReadPack, ProviderError> {
    let (app, named) = (context.app, &pack.location);
    let expected = pack.checksums.as_ref();
    let fetched = fetch_pack(app, context.manifest, named, expected).await?;
    let reader = PackweavePackReader::parse(fetched.location, &fetched.bytes)?;
    let index = reader.fetch_index(&app.cached_http).await?;
    let content_files = index
        .files
        .iter()
        .filter_map(|file| Some((file.content_type()?, file)));

    let contents = PackweaveContents {
        context,
        reader: &reader,
        side,
    };
    let tasks = content_files.map(|(kind, file)| contents.resolve(kind, file));
    let downloads: Vec<Option<ResolvedPackage>> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    let copied = copied_files(&folder_of(&named.to_string()), &index, side)?;

    Ok(ReadPack {
        checksums: pack.checksums.clone(),
        packages: downloads.into_iter().flatten().chain(copied).collect(),
    })
}

struct PackweaveContents<'a> {
    context: &'a ResolveContext<'a>,
    reader: &'a PackweavePackReader,
    side: Side,
}

impl PackweaveContents<'_> {
    async fn resolve(
        &self,
        kind: PackweaveContentType,
        file: &PackweaveIndexFile,
    ) -> Result<Option<ResolvedPackage>, ProviderError> {
        let http = &self.context.app.cached_http;
        let task = self.context.parent.task(file.path.to_string());
        let content = self.reader.read_content(http, file).await?;
        task.finish(Outcome::Fetched, None);

        if !content.runs_on().overlaps(self.side) {
            return Ok(None);
        }

        let source = content
            .preferred_source()
            .filter(|source| !source.download_url.is_empty() && !source.filename.is_empty())
            .ok_or_else(|| PackweaveError::NoDownload {
                path: file.path.clone(),
            })?;
        let path = self
            .reader
            .manifest()
            .folder_in_game(kind)?
            .join(&RelativePath::parse(&source.filename)?);
        let download = self.download(&content, source, path).await?;

        Ok(Some(
            IncludedDownload {
                download,
                side: content.runs_on(),
            }
            .into(),
        ))
    }

    async fn download(
        &self,
        content: &PackweaveContent,
        source: &PackweaveSource,
        path: RelativePath,
    ) -> Result<Download, ProviderError> {
        let hashes: BTreeMap<ChecksumAlgorithm, String> = [
            (ChecksumAlgorithm::Sha1, &source.sha1),
            (ChecksumAlgorithm::Sha512, &source.sha512),
        ]
        .into_iter()
        .filter_map(|(algorithm, hash)| Some((algorithm, hash.clone()?)))
        .collect();

        let download = if hashes.is_empty() {
            let unpinned = DownloadAddon {
                url: source.download_url.clone(),
                path,
                checksums: None,
                size: None,
            };
            self.context.pin_download(&unpinned).await?
        } else {
            Download {
                url: source.download_url.clone(),
                path,
                checksums: Checksums::try_from(hashes)?,
                size: source.file_size,
                modrinth: None,
                curseforge: None,
            }
        };

        Ok(Download {
            modrinth: modrinth_origin(content, source),
            curseforge: curseforge_origin(content, source),
            ..download
        })
    }
}

fn curseforge_origin(
    content: &PackweaveContent,
    source: &PackweaveSource,
) -> Option<CurseForgeOrigin> {
    if content.preferred != PackweaveProvider::Curseforge {
        return None;
    }

    Some(CurseForgeOrigin {
        project_id: source.id.as_ref()?.parse().ok()?,
        project_title: Some(content.name.clone()),
        file_id: source.version_id.as_ref()?.parse().ok()?,
    })
}

fn modrinth_origin(content: &PackweaveContent, source: &PackweaveSource) -> Option<ModrinthOrigin> {
    if content.preferred != PackweaveProvider::Modrinth {
        return None;
    }

    Some(ModrinthOrigin {
        project_id: source.id.clone()?,
        project_slug: Some(source.slug.clone()),
        project_title: content.name.clone(),
        version_id: source.version_id.clone()?,
    })
}

fn copied_files(
    pack_folder: &str,
    index: &PackweaveIndex,
    target_side: Side,
) -> Result<Vec<ResolvedPackage>, ProviderError> {
    let mut by_side = Vec::new();

    for side in [Side::Both, Side::Client, Side::Server] {
        if !side.overlaps(target_side) {
            continue;
        }

        let files = index
            .files
            .iter()
            .filter(|file| file.runs_on() == side)
            .filter_map(|file| Some((file.copied_to()?, file)))
            .map(|(destination, file)| pinned_file(destination, file))
            .collect::<Result<Vec<_>, ProviderError>>()?;
        if files.is_empty() {
            continue;
        }

        let folder = PinnedFolder {
            location: pack_folder.to_owned(),
            files,
        };
        by_side.push(ResolvedPackage {
            meta: PackageMeta {
                side,
                ..PackageMeta::default()
            },
            ..ResolvedPackage::of_inputs(vec![PinnedInput::Folder(folder)])
        });
    }

    Ok(by_side)
}

fn pinned_file(
    destination: RelativePath,
    file: &PackweaveIndexFile,
) -> Result<PinnedFile, ProviderError> {
    Ok(PinnedFile {
        path_in_folder: file.path.as_path().to_owned(),
        destination,
        checksums: Checksums::new(ChecksumAlgorithm::Sha1, file.sha1.clone())
            .map_err(PackweaveError::invalid_checksums(&file.path))?,
        executable: false,
        url: None,
    })
}
