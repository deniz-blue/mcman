use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{addons::download::DownloadAddon, manifest::PackFormat, target::TargetEntry};
use mcman_modpack::packweave::{
    PackweaveContent, PackweaveContentType, PackweavePackBuilder, PackweavePackHeader,
    PackweaveProvider, PackweaveSource,
};
use mcman_types::Side;
use miette::{bail, Result};

use crate::export::{loaders::loader_versions, store_texts};
use crate::project::targets::SelectedTarget;
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    context::AppContext,
    identified::{IdentifiedFile, IdentifiedFiles},
    package_cache::object_file::ObjectFile,
};

pub fn needs_files(entry: &TargetEntry) -> bool {
    match entry.downloads_if_only_downloads() {
        Some(downloads) => downloads.into_iter().any(|download| {
            let installed_at = entry.directory.join(&download.path);

            download.checksum(ChecksumAlgorithm::Sha1).is_none()
                || PackweaveContentType::of_installed_file(&installed_at).is_none()
        }),
        None => true,
    }
}

pub async fn export(
    ctx: &AppContext,
    target: SelectedTarget<'_, '_>,
    files: &[TargetFile],
) -> Result<Vec<ObjectFile>> {
    let header = pack_header(target)?;
    let listed: Vec<_> = files
        .iter()
        .filter_map(TargetFile::addon_download)
        .collect();
    let mut export = PackweaveExport {
        ctx,
        identified: IdentifiedFiles::find(ctx, &listed).await?,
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

fn pack_header(target: SelectedTarget<'_, '_>) -> Result<PackweavePackHeader> {
    let meta = &target.declared.scope.meta;
    let mut versions = loader_versions(&target.locked.platforms, PackFormat::Packweave)?;
    let Some(minecraft) = versions.remove("minecraft") else {
        bail!("a packweave pack needs a Minecraft version, so declare `platform minecraft`");
    };
    if versions.len() > 1 {
        bail!("a packweave pack has one loader, but this target declares several");
    }

    Ok(PackweavePackHeader {
        name: meta.pack_name(&target.locked.name).to_owned(),
        version: meta.get("version").cloned(),
        minecraft,
        loader: versions.pop_first(),
    })
}

fn content_of(
    side: Side,
    download: &DownloadAddon,
    sha1: String,
    byte_count: Option<u64>,
    identified: Option<&IdentifiedFile>,
) -> PackweaveContent {
    let file = PackweaveSource {
        filename: download.path.file_name().unwrap_or_default().to_owned(),
        download_url: download.url.clone(),
        sha1: Some(sha1),
        sha512: download
            .checksum(ChecksumAlgorithm::Sha512)
            .map(str::to_owned),
        file_size: byte_count,
        ..PackweaveSource::default()
    };
    let (name, provider, source) = match identified {
        Some(IdentifiedFile::Modrinth { project, version }) => (
            project.title.clone(),
            PackweaveProvider::Modrinth,
            PackweaveSource {
                id: Some(project.id.to_string()),
                slug: project.slug.clone(),
                version_id: Some(version.clone()),
                ..file
            },
        ),
        Some(IdentifiedFile::CurseForge { .. }) | None => (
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
    identified: IdentifiedFiles,
    builder: PackweavePackBuilder,
    files: Vec<ObjectFile>,
}

impl PackweaveExport<'_> {
    async fn add_download(&mut self, file: &TargetFile, download: &DownloadAddon) -> Result<()> {
        let Some(kind) = PackweaveContentType::of_installed_file(&file.path) else {
            return self.add_override(file).await;
        };

        let (sha1, size) = if let Some(sha1) = download.checksum(ChecksumAlgorithm::Sha1) {
            (sha1.to_owned(), download.size)
        } else {
            let cached = file.cached_at_path()?;
            (
                self.ctx
                    .store
                    .objects()
                    .digest(&cached.object.key, ChecksumAlgorithm::Sha1)
                    .await?,
                Some(cached.object.size),
            )
        };

        let identified = self.identified.of(download);
        let content = content_of(file.meta.side(), download, sha1, size, identified);
        self.builder.add_content(kind, &content)?;

        Ok(())
    }

    async fn add_override(&mut self, file: &TargetFile) -> Result<()> {
        if file.meta.overwrite == Some(false) {
            bail!(
                "{} has `meta:overwrite=#false`, but mcman does not write packweave's `.packweaveunlock` yet",
                file.declared_by
            );
        }

        let cached = file.cached_at_path()?;
        let sha1 = self
            .ctx
            .store
            .objects()
            .digest(&cached.object.key, ChecksumAlgorithm::Sha1)
            .await?;
        let added = self
            .builder
            .add_override(&file.path, sha1, file.meta.side())?;
        self.files
            .extend(added.map(|path| ObjectFile { path, ..cached }));

        Ok(())
    }

    async fn finish(self, header: PackweavePackHeader) -> Result<Vec<ObjectFile>> {
        let mut files = self.files;

        files.extend(store_texts(self.ctx, self.builder.finish(header)?).await?);

        Ok(files)
    }
}
