use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

use mcman_io::{checksum::Checksums, fs::FsError, relative_path::RelativePath};
use mcman_model::{
    lockfile::LockedTarget,
    package::{source::download::Download, ResolvedPackage},
};
use mcman_modpack::{
    mrpack::{MrpackEnv, MrpackFile, MrpackHeader, MrpackOverride, MrpackWriter, INDEX_CHECKSUMS},
    PackFormat,
};
use mcman_store::{ObjectStore, StoredObject};
use mcman_types::Side;
use miette::{bail, Result};

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    package_cache::ObjectFile,
    target_file::{FileContents, TargetFile},
};

pub fn needs_files(package: &ResolvedPackage) -> bool {
    match package.plain_downloads() {
        Some(downloads) => downloads
            .into_iter()
            .any(|download| index_fields(download).is_none()),
        None => true,
    }
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    files: &[TargetFile],
) -> Result<ObjectFile> {
    let Some(version) = target.meta.get("version") else {
        bail!("an mrpack needs a version, so declare `meta version=\"…\"`");
    };

    let header = MrpackHeader {
        name: target.meta.pack_name(&target.name).to_owned(),
        version_id: version.clone(),
        summary: target.meta.get("description").cloned(),
        dependencies: loader_versions(&target.platforms, PackFormat::Mrpack)?,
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
        path: RelativePath::parse(&format!("{}.mrpack", target.name))?,
        object: export.store(header).await?,
        executable: false,
    })
}

fn write_archive(
    objects: &ObjectStore,
    path: &Path,
    downloads: Vec<MrpackFile>,
    overrides: Vec<(ObjectFile, Side)>,
    header: MrpackHeader,
) -> Result<()> {
    let file = File::create(path).map_err(FsError::wrap("could not create", path))?;
    let mut writer = MrpackWriter::new(BufWriter::new(file));

    for (file, side) in overrides {
        let entry = MrpackOverride {
            path: file.path,
            contents: objects.open(&file.object.key)?,
            executable: file.executable,
        };
        writer.add_override(entry, side)?;
    }

    for download in downloads {
        writer.add_download(download);
    }

    writer
        .finish(header)?
        .flush()
        .map_err(FsError::wrap("could not write to", path))?;

    Ok(())
}

struct MrpackExport<'a> {
    ctx: &'a AppContext,
    downloads: Vec<MrpackFile>,
    overrides: Vec<(ObjectFile, Side)>,
}

impl MrpackExport<'_> {
    async fn add_file(&mut self, file: &TargetFile) -> Result<()> {
        match &file.contents {
            FileContents::Download { download, .. } => {
                let index_entry = self.index_entry(file, download).await?;
                self.downloads.push(index_entry);
            }
            FileContents::Cached { .. } => {
                self.overrides.push((file.cached_at_path()?, file.side));
            }
        }

        Ok(())
    }

    async fn store(self, header: MrpackHeader) -> Result<StoredObject> {
        let directory = self.ctx.store.tmp()?;
        let archive = directory.path().join("pack.mrpack");
        let objects = self.ctx.store.objects().clone();
        let (written, downloads, overrides) = (archive.clone(), self.downloads, self.overrides);
        tokio::task::spawn_blocking(move || {
            write_archive(&objects, &written, downloads, overrides, header)
        })
        .await
        .expect("writing an mrpack should not panic")?;

        Ok(self.ctx.store.objects().put(&archive).await?)
    }

    async fn index_entry(&self, file: &TargetFile, download: &Download) -> Result<MrpackFile> {
        let (hashes, size) = match index_fields(download) {
            Some(fields) => fields,
            None => self.hash_cached(file, download).await?,
        };

        Ok(MrpackFile {
            env: MrpackEnv::limited_to(file.side),
            ..MrpackFile::new(file.path.clone(), download.url.clone(), hashes, size)
        })
    }

    async fn hash_cached(
        &self,
        file: &TargetFile,
        download: &Download,
    ) -> Result<(Checksums, u64)> {
        let cached = file.cached_at_path()?;
        let found = self
            .ctx
            .store
            .objects()
            .checksum(&cached.object.key, INDEX_CHECKSUMS)
            .await?;
        Ok((download.checksums.clone().merge(found), cached.object.size))
    }
}

fn index_fields(download: &Download) -> Option<(Checksums, u64)> {
    let size = download.size?;

    INDEX_CHECKSUMS
        .iter()
        .all(|algorithm| download.checksums.get(*algorithm).is_some())
        .then(|| (download.checksums.clone(), size))
}
