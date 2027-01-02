use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_model::{addons::download::DownloadAddon, manifest::PackFormat, target::TargetEntry};
use mcman_modpack::mrpack::{MrpackEnv, MrpackFile, MrpackHeader, MrpackWriter, INDEX_CHECKSUMS};
use mcman_store::StoredObject;
use mcman_types::Side;
use miette::{bail, Result};

use crate::export::{loaders::loader_versions, store_archive};
use crate::project::targets::SelectedTarget;
use mcman_check::target_file::TargetFile;
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

pub fn needs_files(entry: &TargetEntry) -> bool {
    match entry.downloads_if_only_downloads() {
        Some(downloads) => downloads
            .iter()
            .any(|download| index_fields(download).is_none()),
        None => true,
    }
}

pub async fn export(
    ctx: &AppContext,
    target: SelectedTarget<'_, '_>,
    files: &[TargetFile],
) -> Result<ObjectFile> {
    let meta = &target.declared.scope.meta;
    let Some(version) = meta.get("version") else {
        bail!("an mrpack needs a version, so declare `meta version=\"…\"`");
    };

    let header = MrpackHeader {
        name: meta.pack_name(&target.locked.name).to_owned(),
        version_id: version.clone(),
        summary: meta.get("description").cloned(),
        dependencies: loader_versions(&target.locked.platforms, PackFormat::Mrpack)?,
    };
    let mut export = MrpackExport {
        ctx,
        downloads: Vec::new(),
        overrides: Vec::new(),
    };

    for file in files {
        export.add_file(file).await?;
    }

    Ok(ObjectFile {
        path: RelativePath::parse(&format!("{}.mrpack", target.locked.name))?,
        object: export.store(header).await?,
        executable: false,
    })
}

struct MrpackExport<'a> {
    ctx: &'a AppContext,
    downloads: Vec<MrpackFile>,
    overrides: Vec<(ObjectFile, Side)>,
}

impl MrpackExport<'_> {
    async fn add_file(&mut self, file: &TargetFile) -> Result<()> {
        match file.contents.download() {
            Some(download) => {
                let index_entry = self.index_entry(file, download).await?;
                self.downloads.push(index_entry);
            }
            None => self
                .overrides
                .push((file.cached_at_path()?, file.meta.side())),
        }

        Ok(())
    }

    async fn store(self, header: MrpackHeader) -> Result<StoredObject> {
        let (downloads, overrides) = (self.downloads, self.overrides);

        store_archive(self.ctx, move |objects, sink| {
            let mut writer = MrpackWriter::new(sink);
            for (file, side) in overrides {
                writer.add_override(file.into_override(objects)?, side)?;
            }
            for download in downloads {
                writer.add_download(download);
            }

            Ok(writer.finish(header)?)
        })
        .await
    }

    async fn index_entry(&self, file: &TargetFile, download: &DownloadAddon) -> Result<MrpackFile> {
        let (hashes, size) = match index_fields(download) {
            Some(fields) => fields,
            None => self.hash_cached(file, download).await?,
        };

        Ok(MrpackFile {
            env: MrpackEnv::limited_to(file.meta.side()),
            ..MrpackFile::new(file.path.clone(), download.url.clone(), hashes, size)
        })
    }

    async fn hash_cached(
        &self,
        file: &TargetFile,
        download: &DownloadAddon,
    ) -> Result<(Checksums, u64)> {
        let cached = file.cached_at_path()?;
        let found = self
            .ctx
            .store
            .objects()
            .checksum(&cached.object.key, INDEX_CHECKSUMS)
            .await?;
        let checksums = match download.checksums.clone() {
            Some(listed) => listed.merge(found),
            None => found,
        };

        Ok((checksums, cached.object.size))
    }
}

fn index_fields(download: &DownloadAddon) -> Option<(Checksums, u64)> {
    let size = download.size?;
    let checksums = download.checksums.as_ref()?;

    INDEX_CHECKSUMS
        .iter()
        .all(|algorithm| checksums.get(*algorithm).is_some())
        .then(|| (checksums.clone(), size))
}
