use mcman_io::checksum::ChecksumAlgorithm;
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
use mcman_types::Side;
use miette::{bail, Result};

use crate::{
    context::AppContext, export::loaders::loader_versions, package_cache::ObjectFile,
    target_file::TargetFile,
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
    files: &[TargetFile],
) -> Result<Vec<ObjectFile>> {
    let header = pack_header(target)?;
    let mut export = PackweaveExport {
        ctx,
        builder: PackweavePackBuilder::default(),
        files: Vec::new(),
    };

    for file in files {
        match file.contents.download() {
            Some(download) => export.add_download(file, download).await?,
            None => export.add_override(file).await?,
        }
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
    side: Side,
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
                slug: origin
                    .project_slug
                    .clone()
                    .unwrap_or_else(|| origin.project_id.clone()),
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

    PackweaveContent::added_by_author(name, side, provider, source)
}

struct PackweaveExport<'a> {
    ctx: &'a AppContext,
    builder: PackweavePackBuilder,
    files: Vec<ObjectFile>,
}

impl PackweaveExport<'_> {
    async fn add_download(&mut self, file: &TargetFile, download: &Download) -> Result<()> {
        let Some(kind) = PackweaveContentType::of_installed_file(&file.path) else {
            return self.add_override(file).await;
        };

        let (sha1, size) = match download.checksums.get(ChecksumAlgorithm::Sha1) {
            Some(sha1) => (sha1.to_owned(), download.size),
            None => {
                let cached = file.cached_at_path()?;
                (self.sha1_of(&cached).await?, Some(cached.object.size))
            }
        };

        self.builder
            .add_content(kind, &content_of(file.side, download, sha1, size))?;

        Ok(())
    }

    async fn add_override(&mut self, file: &TargetFile) -> Result<()> {
        if file.overwrite == Some(false) {
            bail!(
                "{} has `meta:overwrite=#false`, but mcman does not write packweave's `.packweaveunlock` yet",
                file.declared_by
            );
        }

        let cached = file.cached_at_path()?;
        let sha1 = self.sha1_of(&cached).await?;
        let added = self.builder.add_override(&file.path, sha1, file.side)?;
        self.files
            .extend(added.map(|path| ObjectFile { path, ..cached }));

        Ok(())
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
