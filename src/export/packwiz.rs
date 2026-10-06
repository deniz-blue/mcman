use miette::Result;

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    lockfile::{LockedTarget, PackageEntry},
    modpack::{
        packwiz::{PackwizMetafile, PackwizPackBuilder, PackwizPackHeader, HASH_FORMAT},
        PackFormat,
    },
    package::Package,
    package_cache::CachedPackages,
    store::ObjectFile,
};

pub fn needs_files(package: &Package) -> bool {
    matches!(package, Package::Built(_) | Package::Extracted(_))
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    cached: &CachedPackages,
) -> Result<Vec<ObjectFile>> {
    let mut export = PackwizExport {
        ctx,
        cached,
        builder: PackwizPackBuilder::default(),
        files: Vec::new(),
    };

    for entry in target.package_entries() {
        export.add_package(&entry).await?;
    }

    export
        .finish(PackwizPackHeader {
            name: target.meta.pack_name(&target.name).to_owned(),
            author: target.meta.get("author").cloned(),
            version: target.meta.get("version").cloned(),
            description: target.meta.get("description").cloned(),
            versions: loader_versions(&target.platforms, PackFormat::Packwiz)?,
        })
        .await
}

struct PackwizExport<'a> {
    ctx: &'a AppContext,
    cached: &'a CachedPackages,
    builder: PackwizPackBuilder,
    files: Vec<ObjectFile>,
}

impl PackwizExport<'_> {
    async fn add_package(&mut self, entry: &PackageEntry<'_>) -> Result<()> {
        match entry.package {
            Package::Built(_) | Package::Extracted(_) => {
                for file in self.cached.files_of(entry)? {
                    self.add_file(file.in_directory(entry.directory)).await?;
                }
            }
            Package::Downloads(downloads) => {
                for download in downloads {
                    self.builder.add_metafile(
                        &entry.directory.join(&download.path),
                        &PackwizMetafile::from_download(download),
                    )?;
                }
            }
        }

        Ok(())
    }

    async fn add_file(&mut self, file: ObjectFile) -> Result<()> {
        let hash = self
            .ctx
            .store
            .digest_object(&file.object.key, HASH_FORMAT)
            .await?;

        self.builder.add_file(file.path.clone(), hash);
        self.files.push(file);

        Ok(())
    }

    async fn finish(self, header: PackwizPackHeader) -> Result<Vec<ObjectFile>> {
        let mut files = self.files;

        for text in self.builder.finish(header)? {
            files.push(ObjectFile {
                object: self.ctx.store.put_bytes(text.text.as_bytes()).await?,
                path: text.path,
                executable: false,
            });
        }

        Ok(files)
    }
}
