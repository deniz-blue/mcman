use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    lockfile::LockedTarget,
    manifest::PackFormat,
    package::{
        source::{curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin},
        ResolvedPackage,
    },
};
use mcman_modpack::{
    packwiz::{
        PackwizCurseForgeDownload, PackwizCurseForgeMetafile, PackwizCurseForgeUpdate,
        PackwizCurseForgeUpdates, PackwizDownloadMode, PackwizHashFormat, PackwizListedMetafile,
        PackwizMetafile, PackwizMetafileUpdate, PackwizModrinthUpdate, PackwizOption,
        PackwizPackBuilder, PackwizPackHeader, HASH_FORMAT, PACKWIZ_IGNORE, UNSUP_TOML,
        UNSUP_VERSION,
    },
    Insertion,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::{bail, IntoDiagnostic, Result, WrapErr};

use crate::{
    context::AppContext, export::loaders::loader_versions, package_cache::ObjectFile,
    target_file::TargetFile,
};

pub fn needs_files(package: &ResolvedPackage) -> bool {
    package.plain_downloads().is_none()
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    files: &[TargetFile],
    parent: &TaskHandle,
    only_in: &str,
) -> Result<Vec<ObjectFile>> {
    let mut export = PackwizExport {
        ctx,
        builder: PackwizPackBuilder::default(),
        files: Vec::new(),
        marks_loose_files: target.kind.side() != Side::Both,
    };

    let unsup_toml = RelativePath::parse(UNSUP_TOML).into_diagnostic()?;
    let mut flavors = None;

    for file in files {
        match file.contents.download() {
            Some(download) => export.add_download(file, download)?,
            None if file.path == unsup_toml => flavors = Some(export.add_beside_pack(file)?),
            None => export.add_loose_file(file).await?,
        }
    }

    let unsup = target.meta.get(UNSUP_VERSION);
    let mut versions = loader_versions(&target.platforms, PackFormat::Packwiz)?;
    versions.extend(unsup.map(|version| (UNSUP_VERSION.to_owned(), version.clone())));

    if let Some(flavors) = flavors {
        let packwiz_ignore = RelativePath::parse(PACKWIZ_IGNORE).into_diagnostic()?;
        if !files.iter().any(|file| file.path == packwiz_ignore) {
            export.builder.keep_out_of_index(unsup_toml);
        }
        if unsup.is_none() {
            parent.warn(format!(
                "unsup only reads `unsup.toml` when the pack says which unsup it is for, so add `meta unsup=\"…\"` with the version your players run{only_in}"
            ));
        }
        let missing = export
            .builder
            .metafiles_missing_from(&flavors)
            .into_diagnostic()
            .wrap_err("could not read `unsup.toml`")?;
        if !missing.is_empty() {
            parent.warn(format!(
                "`unsup.toml` gives flavors to metafiles the pack does not have, so they do nothing{only_in}: {}",
                missing.join(", ")
            ));
        }
    }

    export
        .finish(PackwizPackHeader {
            name: target.meta.pack_name(&target.name).to_owned(),
            author: target.meta.get("author").cloned(),
            version: target.meta.get("version").cloned(),
            description: target.meta.get("description").cloned(),
            versions,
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
            curseforge: None,
        }),
        ..metafile
    }
}

fn as_curseforge_metafile(
    metafile: PackwizMetafile,
    origin: &CurseForgeOrigin,
    checksums: &Checksums,
) -> PackwizCurseForgeMetafile {
    let (hash_format, hash) = match checksums.get(ChecksumAlgorithm::Sha1) {
        Some(sha1) => (ChecksumAlgorithm::Sha1, sha1),
        None => checksums.strongest(),
    };

    PackwizCurseForgeMetafile {
        name: origin.project_title.clone().unwrap_or(metafile.name),
        filename: metafile.filename,
        side: metafile.side,
        download: PackwizCurseForgeDownload {
            hash_format: PackwizHashFormat::Checksum(hash_format),
            hash: hash.to_owned(),
            mode: PackwizDownloadMode::CurseForge,
        },
        update: PackwizCurseForgeUpdates {
            curseforge: PackwizCurseForgeUpdate {
                file_id: origin.file_id,
                project_id: origin.project_id,
            },
        },
        option: metafile.option,
    }
}

fn named(mut metafile: PackwizListedMetafile, name: String) -> PackwizListedMetafile {
    match &mut metafile {
        PackwizListedMetafile::ByUrl(metafile) => metafile.name = name,
        PackwizListedMetafile::OnCurseForge(metafile) => metafile.name = name,
    }

    metafile
}

struct PackwizExport<'a> {
    ctx: &'a AppContext,
    builder: PackwizPackBuilder,
    files: Vec<ObjectFile>,
    marks_loose_files: bool,
}

impl PackwizExport<'_> {
    fn add_download(&mut self, file: &TargetFile, download: &Download) -> Result<()> {
        let option = file.optional.as_ref().map(|choice| PackwizOption {
            optional: true,
            description: choice.description.clone(),
            default: choice.on_by_default,
        });
        let metafile = PackwizMetafile {
            side: file.side,
            option,
            ..PackwizMetafile::new(&download.path, download.url.clone(), &download.checksums)
        };
        let metafile = match (&download.curseforge, &download.modrinth) {
            (Some(origin), _) => PackwizListedMetafile::OnCurseForge(as_curseforge_metafile(
                metafile,
                origin,
                &download.checksums,
            )),
            (None, Some(origin)) => {
                PackwizListedMetafile::ByUrl(as_modrinth_metafile(metafile, origin))
            }
            (None, None) => PackwizListedMetafile::ByUrl(metafile),
        };
        let metafile = match &file.display_name {
            Some(name) => named(metafile, name.clone()),
            None => metafile,
        };
        let preserve = file.overwrite == Some(false);
        self.builder
            .add_metafile(&file.path, Some(file.metafile_name()), &metafile, preserve)?;

        Ok(())
    }

    async fn add_loose_file(&mut self, file: &TargetFile) -> Result<()> {
        let side = file.side;
        if side != Side::Both && !self.marks_loose_files {
            bail!(
                "{} is for the {side} only, but a packwiz pack can only mark a download that way, so add `url=` to the `use file` or give the target `side=\"{side}\"`",
                file.declared_by
            );
        }

        if file.optional.is_some() {
            bail!(
                "{} is optional, but a packwiz pack can only mark a download that way, so add `url=` to the `use file`",
                file.declared_by
            );
        }

        let cached = file.cached_at_path()?;
        let checksums = self
            .ctx
            .store
            .objects()
            .checksum(&cached.object.key, [HASH_FORMAT])
            .await?;
        let hash = checksums
            .get(HASH_FORMAT)
            .expect("ObjectStore::checksum computes every algorithm it is given");

        let preserve = file.overwrite == Some(false);
        let insertion = self
            .builder
            .add_file(cached.path.clone(), hash.to_owned(), preserve)?;
        if insertion == Insertion::Added {
            self.files.push(cached);
        }

        Ok(())
    }

    fn add_beside_pack(&mut self, file: &TargetFile) -> Result<String> {
        let cached = file.cached_at_path()?;
        let opened = self
            .ctx
            .store
            .objects()
            .open(&cached.object.key)
            .into_diagnostic()?;
        let text = std::io::read_to_string(opened).into_diagnostic()?;
        self.files.push(cached);

        Ok(text)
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
