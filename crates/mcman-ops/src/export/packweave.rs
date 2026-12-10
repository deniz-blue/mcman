use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    package::source::download::Download,
};
use mcman_modpack::{
    packweave::{
        PackweaveContent, PackweaveContentType, PackweavePackBuilder, PackweavePackHeader,
        PackweaveProvider, PackweaveSource,
    },
    PackFormat,
};
use miette::{bail, miette, Result};

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    package_cache::{CachedPackages, ObjectFile},
};

pub fn needs_files(entry: &PackageEntry<'_>) -> bool {
    match entry.package.plain_downloads() {
        Some(downloads) => downloads.into_iter().any(|download| {
            let installed_at = entry.directory.join(&download.path);

            download.checksums.get(ChecksumAlgorithm::Sha1).is_none()
                || PackweaveContentType::of_installed_file(&installed_at).is_none()
        }),
        None => true,
    }
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    cached: &CachedPackages,
) -> Result<Vec<ObjectFile>> {
    let header = pack_header(target)?;
    let mut export = PackweaveExport {
        ctx,
        cached,
        builder: PackweavePackBuilder::default(),
        files: Vec::new(),
    };

    for entry in target.package_entries() {
        export.add_package(&entry).await?;
    }

    export.finish(header).await
}

fn pack_header(target: &LockedTarget) -> Result<PackweavePackHeader> {
    let mut versions = loader_versions(&target.platforms, PackFormat::Packweave)?;
    let Some(minecraft) = versions.remove("minecraft") else {
        bail!("a packweave pack needs a Minecraft version, so declare `platform minecraft`");
    };
    if versions.len() > 1 {
        bail!("a packweave pack has one loader, but this target declares several");
    }

    Ok(PackweavePackHeader {
        name: target.meta.pack_name(&target.name).to_owned(),
        version: target.meta.get("version").cloned(),
        minecraft,
        loader: versions.pop_first(),
    })
}

fn content_of(
    entry: &PackageEntry<'_>,
    download: &Download,
    sha1: String,
    size: Option<u64>,
) -> PackweaveContent {
    let file = PackweaveSource {
        filename: download.path.file_name().unwrap_or_default().to_owned(),
        download_url: download.url.clone(),
        sha1: Some(sha1),
        sha512: download
            .checksums
            .get(ChecksumAlgorithm::Sha512)
            .map(str::to_owned),
        file_size: size,
        ..PackweaveSource::default()
    };
    let (name, provider, source) = match &download.modrinth {
        Some(origin) => (
            origin.project_title.clone(),
            PackweaveProvider::Modrinth,
            PackweaveSource {
                id: Some(origin.project_id.clone()),
                slug: origin.project_slug.clone(),
                version_id: Some(origin.version_id.clone()),
                ..file
            },
        ),
        None => (
            download.path.file_stem().unwrap_or_default().to_owned(),
            PackweaveProvider::Url,
            PackweaveSource {
                url: Some(download.url.clone()),
                ..file
            },
        ),
    };

    PackweaveContent::added_by_author(name, entry.package.meta.side, provider, source)
}

struct PackweaveExport<'a> {
    ctx: &'a AppContext,
    cached: &'a CachedPackages,
    builder: PackweavePackBuilder,
    files: Vec<ObjectFile>,
}

impl<'a> PackweaveExport<'a> {
    async fn add_package(&mut self, entry: &PackageEntry<'_>) -> Result<()> {
        match entry.package.plain_downloads() {
            Some(downloads) => {
                for download in downloads {
                    self.add_download(entry, download).await?;
                }
            }
            None => {
                for file in self.cached.files_of(entry)? {
                    match entry.package.download_of_local_file(&file.path) {
                        Some(download) => self.add_download(entry, &download).await?,
                        None => self.add_override(entry, file).await?,
                    }
                }
            }
        }

        Ok(())
    }

    async fn add_download(&mut self, entry: &PackageEntry<'_>, download: &Download) -> Result<()> {
        let installed_at = entry.directory.join(&download.path);
        let Some(kind) = PackweaveContentType::of_installed_file(&installed_at) else {
            let file = self.cached_file(entry, &download.path)?;
            return self.add_override(entry, file).await;
        };

        let (sha1, size) = match download.checksums.get(ChecksumAlgorithm::Sha1) {
            Some(sha1) => (sha1.to_owned(), download.size),
            None => {
                let file = self.cached_file(entry, &download.path)?;
                (self.sha1_of(file).await?, Some(file.object.size))
            }
        };

        self.builder
            .add_content(kind, &content_of(entry, download, sha1, size))?;

        Ok(())
    }

    async fn add_override(&mut self, entry: &PackageEntry<'_>, file: &ObjectFile) -> Result<()> {
        if entry.package.meta.overwrite == Some(false) {
            bail!(
                "{} has `meta:overwrite=#false`, but mcman does not write packweave's `.packweaveunlock` yet",
                entry.label
            );
        }

        let sha1 = self.sha1_of(file).await?;
        let installed_at = entry.directory.join(&file.path);
        let added = self
            .builder
            .add_override(&installed_at, sha1, entry.package.meta.side)?;
        self.files.extend(added.map(|path| ObjectFile {
            path,
            ..file.clone()
        }));

        Ok(())
    }

    fn cached_file(&self, entry: &PackageEntry<'_>, path: &RelativePath) -> Result<&'a ObjectFile> {
        self.cached
            .files_of(entry)?
            .iter()
            .find(|file| file.path == *path)
            .ok_or_else(|| miette!("`{path}` of {} is not in the cache", entry.label))
    }

    async fn sha1_of(&self, file: &ObjectFile) -> Result<String> {
        let checksums = self
            .ctx
            .store
            .objects()
            .checksum(&file.object.key, [ChecksumAlgorithm::Sha1])
            .await?;

        Ok(checksums
            .get(ChecksumAlgorithm::Sha1)
            .expect("ObjectStore::checksum computes every algorithm it is given")
            .to_owned())
    }

    async fn finish(self, header: PackweavePackHeader) -> Result<Vec<ObjectFile>> {
        let mut files = self.files;

        for text in self.builder.finish(header)? {
            files.push(ObjectFile {
                object: self
                    .ctx
                    .store
                    .objects()
                    .put_bytes(text.text.as_bytes())
                    .await?,
                path: text.path,
                executable: false,
            });
        }

        Ok(files)
    }
}
