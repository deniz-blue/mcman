use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    package::{
        source::{download::Download, modrinth::ModrinthOrigin},
        ResolvedPackage,
    },
};
use mcman_modpack::{
    packwiz::{
        PackwizMetafile, PackwizMetafileUpdate, PackwizModrinthUpdate, PackwizPackBuilder,
        PackwizPackHeader, HASH_FORMAT,
    },
    Insertion, PackFormat,
};
use mcman_types::Side;
use miette::{bail, Result};

use crate::{
    context::AppContext,
    export::loaders::loader_versions,
    package_cache::{CachedPackages, ObjectFile},
};

pub fn needs_files(package: &ResolvedPackage) -> bool {
    package.plain_downloads().is_none()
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
        marks_loose_files: target.kind.side() != Side::Both,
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

fn as_modrinth_metafile(metafile: PackwizMetafile, origin: &ModrinthOrigin) -> PackwizMetafile {
    PackwizMetafile {
        name: origin.project_title.clone(),
        update: Some(PackwizMetafileUpdate {
            modrinth: Some(PackwizModrinthUpdate {
                mod_id: origin.project_id.clone(),
                version: origin.version_id.clone(),
            }),
        }),
        ..metafile
    }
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
        match entry.package.plain_downloads() {
            None => {
                for file in self.cached.files_of(entry)? {
                    match entry.package.download_of_local_file(&file.path) {
                        Some(download) => self.add_download(entry, &download)?,
                        None => self.add_loose_file(entry, file).await?,
                    }
                }
            }
            Some(downloads) => {
                for download in downloads {
                    self.add_download(entry, download)?;
                }
            }
        }

        Ok(())
    }

    fn add_download(&mut self, entry: &PackageEntry<'_>, download: &Download) -> Result<()> {
        let metafile = PackwizMetafile {
            side: entry.package.meta.side,
            ..PackwizMetafile::new(&download.path, download.url.clone(), &download.checksums)
        };
        let metafile = match &download.modrinth {
            Some(origin) => as_modrinth_metafile(metafile, origin),
            None => metafile,
        };
        let slug = download
            .modrinth
            .as_ref()
            .map(|origin| origin.project_slug.as_str());

        self.builder
            .add_metafile(&entry.directory.join(&download.path), slug, &metafile)?;

        Ok(())
    }

    async fn add_loose_file(&mut self, entry: &PackageEntry<'_>, file: &ObjectFile) -> Result<()> {
        let side = entry.package.meta.side;
        if side != Side::Both && !self.marks_loose_files {
            bail!(
                "{} is for the {side} only, but a packwiz pack can only mark a download that way, so add `url=` to the `use file` or give the target `side=\"{side}\"`",
                entry.label
            );
        }

        let file = file.in_directory(entry.directory);
        let checksums = self
            .ctx
            .store
            .objects()
            .checksum(&file.object.key, [HASH_FORMAT])
            .await?;
        let hash = checksums
            .get(HASH_FORMAT)
            .expect("ObjectStore::checksum computes every algorithm it is given");

        let preserve = entry.package.meta.overwrite == Some(false);
        let insertion = self
            .builder
            .add_file(file.path.clone(), hash.to_owned(), preserve)?;
        if insertion == Insertion::Added {
            self.files.push(file);
        }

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
