use std::io::Cursor;

use miette::{bail, Result};

use crate::{
    context::AppContext,
    core::{checksum::Checksums, relative_path::RelativePath},
    export::loaders::loader_versions,
    lockfile::{LockedTarget, PackageEntry},
    modpack::{
        mrpack::{MrpackFile, MrpackHeader, MrpackOverride, MrpackWriter, INDEX_CHECKSUMS},
        PackFormat,
    },
    package::{source::download::Download, Package},
    package_cache::CachedPackages,
    store::ObjectFile,
};

pub fn needs_files(package: &Package) -> bool {
    match package {
        Package::Downloads(downloads) => downloads
            .iter()
            .any(|download| index_fields(download).is_none()),
        Package::Built(_) | Package::Extracted(_) => true,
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

    let mut export = MrpackExport {
        ctx,
        cached,
        writer: MrpackWriter::new(Cursor::new(Vec::new())),
    };

    for entry in target.package_entries() {
        export.add_package(&entry).await?;
    }

    let archive = export.writer.finish(MrpackHeader {
        name: target.meta.pack_name(&target.name).to_owned(),
        version_id: version.clone(),
        summary: target.meta.get("description").cloned(),
        dependencies: loader_versions(&target.platforms, PackFormat::Mrpack)?,
    })?;

    Ok(ObjectFile {
        path: RelativePath::parse(&format!("{}.mrpack", target.name))?,
        object: ctx.store.put_bytes(&archive.into_inner()).await?,
        executable: false,
    })
}

struct MrpackExport<'a> {
    ctx: &'a AppContext,
    cached: &'a CachedPackages,
    writer: MrpackWriter<Cursor<Vec<u8>>>,
}

impl MrpackExport<'_> {
    async fn add_package(&mut self, entry: &PackageEntry<'_>) -> Result<()> {
        match entry.package {
            Package::Built(_) | Package::Extracted(_) => {
                for file in self.cached.files_of(entry)? {
                    self.add_override(&file.in_directory(entry.directory))
                        .await?;
                }
            }
            Package::Downloads(downloads) => {
                for download in downloads {
                    let index_entry = self.index_entry(entry, download).await?;
                    self.writer.add_download(index_entry);
                }
            }
        }

        Ok(())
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

        Ok(MrpackFile::new(
            entry.directory.join(&download.path),
            download.url.clone(),
            hashes,
            size,
        ))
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
            .checksum_object(&file.object.key, INDEX_CHECKSUMS)
            .await?;
        Ok((download.checksums.clone().merge(found), file.object.size))
    }

    async fn add_override(&mut self, file: &ObjectFile) -> Result<()> {
        let bytes = self.ctx.store.read_object(&file.object.key).await?;
        let entry = MrpackOverride {
            path: file.path.clone(),
            bytes,
            executable: file.executable,
        };

        Ok(self.writer.add_override(&entry, None)?)
    }
}

fn index_fields(download: &Download) -> Option<(Checksums, u64)> {
    let size = download.size?;

    INDEX_CHECKSUMS
        .iter()
        .all(|algorithm| download.checksums.get(*algorithm).is_some())
        .then(|| (download.checksums.clone(), size))
}
