use std::collections::BTreeMap;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonSource,
    },
    lockfile::File,
};
use mcman_modpack::packweave::{
    PackweaveContent, PackweaveContentType, PackweaveError, PackweaveIndex, PackweaveIndexFile,
    PackweavePackReader, PackweaveProvider, PackweaveSource, INDEX_JSON,
};
use mcman_output::Outcome;
use mcman_types::Side;

use crate::{
    addon::ResolveContext,
    concurrency::join_at_most,
    context::CONCURRENCY,
    error::ProviderError,
    include::{
        check_file_beside_pack, fetch_pack, on_side, pack_file, pack_file_name, NamedPack, ReadPack,
    },
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
    included_from: &AddonSource,
) -> Result<ReadPack, ProviderError> {
    let (app, named) = (context.app, &pack.location);
    let expected = pack.checksums.as_ref();
    let fetched = fetch_pack(app, context.manifest, named, expected).await?;
    let pack_location = fetched.location.clone();
    let manifest_checksums = sha512_of(&fetched.bytes)?;
    let checksums = match pack.checksums.clone() {
        Some(requested) => requested.merge(manifest_checksums),
        None => manifest_checksums,
    };
    let pack_name = pack_file_name(&pack_location)?;
    check_file_beside_pack(included_from, &pack_location, &pack_name)?;
    let reader = PackweavePackReader::parse(fetched.location, &fetched.bytes)?;
    let index_path = RelativePath::parse(INDEX_JSON)?;
    let index_location = check_file_beside_pack(included_from, &pack_location, &index_path)?;
    let index = reader.fetch_index(&app.cached_http).await?;
    let index_bytes = index_location.read_bytes(&app.cached_http).await?;
    let index_file = File {
        checksums: Some(sha512_of(&index_bytes)?),
        ..File::at(index_path)
    };
    let content_files = index
        .files
        .iter()
        .filter_map(|file| Some((file.content_type()?, file)));
    for (_, file) in content_files.clone() {
        check_file_beside_pack(included_from, &pack_location, &file.path)?;
    }

    let contents = PackweaveContents {
        context,
        reader: &reader,
    };
    let tasks = content_files.map(|(kind, file)| contents.resolve(kind, file));
    let mut files: Vec<File> = join_at_most(CONCURRENCY, tasks)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    files.extend(copied_files(&index)?);

    Ok(ReadPack {
        pack: vec![pack_file(&pack.location, checksums)?, index_file],
        files,
    })
}

fn sha512_of(bytes: &[u8]) -> Result<Checksums, ProviderError> {
    let algorithm = ChecksumAlgorithm::Sha512;

    Ok(Checksums::new(algorithm, algorithm.digest(bytes))?)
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
    ) -> Result<File, ProviderError> {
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

        Ok(File {
            addon: listed_source(&content, source),
            meta: on_side(content.runs_on()),
            ..File::from(&download)
        })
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

    match content.preferred {
        PackweaveProvider::Modrinth => {
            Some(AddonSource::Modrinth(ModrinthAddon::new(id, Some(version))))
        }
        PackweaveProvider::Curseforge => Some(AddonSource::CurseForge(CurseForgeAddon {
            project: id,
            version: Some(version),
            channel: None,
        })),
        PackweaveProvider::Url | PackweaveProvider::Local => None,
    }
}

fn copied_files(index: &PackweaveIndex) -> Result<Vec<File>, ProviderError> {
    let mut copied = Vec::new();

    for side in [Side::Both, Side::Client, Side::Server] {
        for file in index.files.iter().filter(|file| file.runs_on() == side) {
            if let Some(destination) = file.copied_to() {
                copied.push(File {
                    meta: on_side(side),
                    ..copied_file(destination, file)?
                });
            }
        }
    }

    Ok(copied)
}

fn copied_file(
    destination: RelativePath,
    file: &PackweaveIndexFile,
) -> Result<File, ProviderError> {
    let checksums = Checksums::new(ChecksumAlgorithm::Sha1, file.sha1.clone())
        .map_err(PackweaveError::invalid_checksums(&file.path))?;

    Ok(File {
        checksums: Some(checksums),
        ..File::copied(file.path.clone(), destination)
    })
}
