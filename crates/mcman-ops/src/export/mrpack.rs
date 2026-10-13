use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

use mcman_io::{checksum::Checksums, fs::FsError, relative_path::RelativePath};
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    package::{source::download::Download, Package, PackageContents},
};
use mcman_modpack::{
    mrpack::{MrpackEnv, MrpackFile, MrpackHeader, MrpackOverride, MrpackWriter, INDEX_CHECKSUMS},
    PackFormat, Side,
};
use mcman_store::{ObjectStore, StoredObject};
use miette::{bail, Result};

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    package_cache::{CachedPackages, ObjectFile},
    resolve::include::pack_side,
};

pub fn needs_files(package: &Package) -> bool {
    match &package.contents {
        PackageContents::Downloads(downloads) => downloads
            .iter()
            .any(|download| index_fields(download).is_none()),
        PackageContents::Built(_) | PackageContents::Extracted(_) | PackageContents::Local(_) => {
            true
        }
    }
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    cached: &CachedPackages,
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
        cached,
        downloads: Vec::new(),
        overrides: Vec::new(),
    };

    for entry in target.package_entries() {
        export.add_package(&entry).await?;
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
    overrides: Vec<(ObjectFile, Option<Side>)>,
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
    cached: &'a CachedPackages,
    downloads: Vec<MrpackFile>,
    overrides: Vec<(ObjectFile, Option<Side>)>,
}

impl MrpackExport<'_> {
    async fn add_package(&mut self, entry: &PackageEntry<'_>) -> Result<()> {
        match &entry.package.contents {
            PackageContents::Built(_)
            | PackageContents::Extracted(_)
            | PackageContents::Local(_) => {
                let files = self.cached.files_of(entry)?;
                let side = entry.package.meta.side.map(pack_side);
                self.overrides.extend(
                    files
                        .iter()
                        .map(|file| (file.in_directory(entry.directory), side)),
                );
            }
            PackageContents::Downloads(downloads) => {
                for download in downloads {
                    let index_entry = self.index_entry(entry, download).await?;
                    self.downloads.push(index_entry);
                }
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

    async fn index_entry(
        &self,
        entry: &PackageEntry<'_>,
        download: &Download,
    ) -> Result<MrpackFile> {
        let (hashes, size) = match index_fields(download) {
            Some(fields) => fields,
            None => self.hash_cached(entry, download).await?,
        };

        Ok(MrpackFile {
            env: entry.package.meta.side.map(pack_side).map(MrpackEnv::only),
            ..MrpackFile::new(
                entry.directory.join(&download.path),
                download.url.clone(),
                hashes,
                size,
            )
        })
    }

    async fn hash_cached(
        &self,
        entry: &PackageEntry<'_>,
        download: &Download,
    ) -> Result<(Checksums, u64)> {
        let cached = self.cached.files_of(entry)?;
        let Some(file) = cached.iter().find(|file| file.path == download.path) else {
            bail!(
                "`{}` is not in the cache, so its mrpack hashes are unknown",
                download.path
            );
        };

        let found = self
            .ctx
            .store
            .objects()
            .checksum(&file.object.key, INDEX_CHECKSUMS)
            .await?;
        Ok((download.checksums.clone().merge(found), file.object.size))
    }
}

fn index_fields(download: &Download) -> Option<(Checksums, u64)> {
    let size = download.size?;

    INDEX_CHECKSUMS
        .iter()
        .all(|algorithm| download.checksums.get(*algorithm).is_some())
        .then(|| (download.checksums.clone(), size))
}
