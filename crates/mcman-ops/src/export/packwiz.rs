use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    package::{Package, PackageContents},
};
use mcman_modpack::{
    packwiz::{PackwizMetafile, PackwizPackBuilder, PackwizPackHeader, PackwizSide, HASH_FORMAT},
    PackFormat,
};
use miette::{bail, Result};

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    package_cache::{CachedPackages, ObjectFile},
    resolve::include::pack_side,
};

pub fn needs_files(package: &Package) -> bool {
    matches!(
        package.contents,
        PackageContents::Built(_) | PackageContents::Extracted(_) | PackageContents::Local(_)
    )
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
        marks_loose_files: target.kind.side().is_some(),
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
    marks_loose_files: bool,
}

impl PackwizExport<'_> {
    async fn add_package(&mut self, entry: &PackageEntry<'_>) -> Result<()> {
        match &entry.package.contents {
            PackageContents::Built(_)
            | PackageContents::Extracted(_)
            | PackageContents::Local(_) => {
                if let Some(side) = entry.package.meta.side.filter(|_| !self.marks_loose_files) {
                    bail!(
                        "{} is for the {side} only, but a packwiz pack can only mark a download that way, so give the target `side=\"{side}\"`",
                        entry.label
                    );
                }

                for file in self.cached.files_of(entry)? {
                    let preserve = entry.package.meta.overwrite == Some(false);
                    self.add_file(file.in_directory(entry.directory), preserve)
                        .await?;
                }
            }
            PackageContents::Downloads(downloads) => {
                for download in downloads {
                    self.builder.add_metafile(
                        &entry.directory.join(&download.path),
                        &PackwizMetafile {
                            side: entry
                                .package
                                .meta
                                .side
                                .map(pack_side)
                                .map(PackwizSide::from),
                            ..PackwizMetafile::new(
                                &download.path,
                                download.url.clone(),
                                &download.checksums,
                            )
                        },
                    )?;
                }
            }
        }

        Ok(())
    }

    async fn add_file(&mut self, file: ObjectFile, preserve: bool) -> Result<()> {
        let checksums = self
            .ctx
            .store
            .objects()
            .checksum(&file.object.key, [HASH_FORMAT])
            .await?;
        let hash = checksums
            .get(HASH_FORMAT)
            .expect("ObjectStore::checksum computes every algorithm it is given");

        self.builder
            .add_file(file.path.clone(), hash.to_owned(), preserve);
        self.files.push(file);

        Ok(())
    }

    async fn finish(self, header: PackwizPackHeader) -> Result<Vec<ObjectFile>> {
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
