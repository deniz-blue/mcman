use std::collections::BTreeMap;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonMeta,
        AddonSource,
    },
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::PinnedInput,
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
    addon::ResolveContext,
    concurrency::join_at_most,
    context::CONCURRENCY,
    error::ProviderError,
    include::{fetch_pack, folder_of, IncludedDownload, NamedPack, ReadPack},
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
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
    };
    let tasks = content_files.map(|(kind, file)| contents.resolve(kind, file));
    let downloads: Vec<Option<ResolvedPackage>> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    let copied = copied_files(&folder_of(&named.to_string()), &index)?;

    Ok(ReadPack {
        checksums: pack.checksums.clone(),
        packages: downloads.into_iter().flatten().chain(copied).collect(),
    })
}

struct PackweaveContents<'a> {
    context: &'a ResolveContext<'a>,
    reader: &'a PackweavePackReader,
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
        let download = self.download(source, path).await?;

        Ok(Some(
            IncludedDownload {
                download,
                side: content.runs_on(),
                source: listed_source(&content, source),
            }
            .into(),
        ))
    }

    async fn download(
        &self,
        source: &PackweaveSource,
        path: RelativePath,
    ) -> Result<DownloadAddon, ProviderError> {
        let hashes: BTreeMap<ChecksumAlgorithm, String> = [
            (ChecksumAlgorithm::Sha1, &source.sha1),
            (ChecksumAlgorithm::Sha512, &source.sha512),
        ]
        .into_iter()
        .filter_map(|(algorithm, hash)| Some((algorithm, hash.clone()?)))
        .collect();

        if hashes.is_empty() {
            let unpinned = DownloadAddon {
                url: source.download_url.clone(),
                path,
                checksums: None,
                size: None,
            };
            return self.context.pin_download(&unpinned).await;
        }

        Ok(DownloadAddon {
            url: source.download_url.clone(),
            path,
            checksums: Some(Checksums::try_from(hashes)?),
            size: source.file_size,
        })
    }
}

fn listed_source(content: &PackweaveContent, source: &PackweaveSource) -> Option<AddonSource> {
    let id = source.id.clone()?;
    let version = source.version_id.clone()?;
    let project = Some(source.slug.clone())
        .filter(|slug| !slug.is_empty())
        .unwrap_or(id);

    match content.preferred {
        PackweaveProvider::Modrinth => Some(AddonSource::Modrinth(ModrinthAddon::new(
            project,
            Some(version),
        ))),
        PackweaveProvider::Curseforge => Some(AddonSource::CurseForge(CurseForgeAddon {
            project,
            version: Some(version),
            channel: None,
        })),
        PackweaveProvider::Url | PackweaveProvider::Local => None,
    }
}

fn copied_files(
    pack_folder: &str,
    index: &PackweaveIndex,
) -> Result<Vec<ResolvedPackage>, ProviderError> {
    let mut by_side = Vec::new();

    for side in [Side::Both, Side::Client, Side::Server] {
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
            meta: AddonMeta {
                side: side.narrowed(),
                ..AddonMeta::default()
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
