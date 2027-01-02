use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{addons::download::DownloadAddon, manifest::PackFormat, target::TargetEntry};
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
use mcman_types::Side;
use miette::{bail, IntoDiagnostic, Result, WrapErr};

use crate::export::{loaders::loader_versions, store_texts};
use crate::project::targets::SelectedTarget;
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    context::AppContext,
    identified::{IdentifiedFile, IdentifiedFiles},
    package_cache::object_file::ObjectFile,
};

pub fn needs_files(entry: &TargetEntry) -> bool {
    entry.downloads_if_only_downloads().is_none()
}

pub struct PackwizFiles {
    pub files: Vec<ObjectFile>,
    pub lacks_unsup_version: bool,
    pub flavors_without_metafile: Vec<String>,
}

pub async fn export(
    ctx: &AppContext,
    target: SelectedTarget<'_, '_>,
    files: &[TargetFile],
) -> Result<PackwizFiles> {
    let listed: Vec<_> = files
        .iter()
        .filter_map(TargetFile::addon_download)
        .collect();
    let mut export = PackwizExport {
        ctx,
        identified: IdentifiedFiles::find(ctx, &listed).await?,
        builder: PackwizPackBuilder::default(),
        files: Vec::new(),
        marks_loose_files: target.declared.target.kind.side() != Side::Both,
    };

    let unsup_toml = RelativePath::parse(UNSUP_TOML).into_diagnostic()?;
    let mut flavors = None;

    for file in files {
        match file.contents.download() {
            Some(download) => export.add_download(file, download).await?,
            None if file.path == unsup_toml => flavors = Some(export.add_beside_pack(file)?),
            None => export.add_loose_file(file).await?,
        }
    }

    let meta = &target.declared.scope.meta;
    let unsup = meta.get(UNSUP_VERSION);
    let mut versions = loader_versions(&target.locked.platforms, PackFormat::Packwiz)?;
    versions.extend(unsup.map(|version| (UNSUP_VERSION.to_owned(), version.clone())));
    let mut lacks_unsup_version = false;
    let mut flavors_without_metafile = Vec::new();

    if let Some(flavors) = flavors {
        let packwiz_ignore = RelativePath::parse(PACKWIZ_IGNORE).into_diagnostic()?;
        if !files.iter().any(|file| file.path == packwiz_ignore) {
            export.builder.keep_out_of_index(unsup_toml);
        }
        lacks_unsup_version = unsup.is_none();
        flavors_without_metafile = export
            .builder
            .metafiles_missing_from(&flavors)
            .into_diagnostic()
            .wrap_err("could not read `unsup.toml`")?;
    }

    let files = export
        .finish(PackwizPackHeader {
            name: meta.pack_name(&target.locked.name).to_owned(),
            author: meta.get("author").cloned(),
            version: meta.get("version").cloned(),
            description: meta.get("description").cloned(),
            versions,
        })
        .await?;

    Ok(PackwizFiles {
        files,
        lacks_unsup_version,
        flavors_without_metafile,
    })
}

fn as_listed_metafile(
    metafile: PackwizMetafile,
    identified: Option<&IdentifiedFile>,
    checksums: &Checksums,
) -> PackwizListedMetafile {
    match identified {
        Some(IdentifiedFile::CurseForge {
            project,
            project_id,
            file,
        }) => {
            let update = PackwizCurseForgeUpdate {
                project_id: *project_id,
                file_id: *file,
            };
            let name = match project {
                Some(project) => project.name.clone(),
                None => metafile.name.clone(),
            };

            PackwizListedMetafile::OnCurseForge(as_curseforge_metafile(
                metafile, name, update, checksums,
            ))
        }
        Some(IdentifiedFile::Modrinth { project, version }) => {
            PackwizListedMetafile::ByUrl(PackwizMetafile {
                name: project.title.clone(),
                update: Some(PackwizMetafileUpdate {
                    modrinth: Some(PackwizModrinthUpdate {
                        mod_id: project.id.to_string(),
                        version: version.clone(),
                    }),
                    curseforge: None,
                }),
                ..metafile
            })
        }
        None => PackwizListedMetafile::ByUrl(metafile),
    }
}

fn as_curseforge_metafile(
    metafile: PackwizMetafile,
    name: String,
    update: PackwizCurseForgeUpdate,
    checksums: &Checksums,
) -> PackwizCurseForgeMetafile {
    let (hash_format, hash) = match checksums.get(ChecksumAlgorithm::Sha1) {
        Some(sha1) => (ChecksumAlgorithm::Sha1, sha1),
        None => checksums.strongest(),
    };

    PackwizCurseForgeMetafile {
        name,
        filename: metafile.filename,
        side: metafile.side,
        download: PackwizCurseForgeDownload {
            hash_format: PackwizHashFormat::Checksum(hash_format),
            hash: hash.to_owned(),
            mode: PackwizDownloadMode::CurseForge,
        },
        update: PackwizCurseForgeUpdates { curseforge: update },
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
    identified: IdentifiedFiles,
    builder: PackwizPackBuilder,
    files: Vec<ObjectFile>,
    marks_loose_files: bool,
}

impl PackwizExport<'_> {
    async fn add_download(&mut self, file: &TargetFile, download: &DownloadAddon) -> Result<()> {
        let option = file.meta.optional.as_ref().map(|choice| PackwizOption {
            optional: true,
            description: choice.description.clone(),
            default: choice.default,
        });
        let hashed;
        let checksums = match &download.checksums {
            Some(listed) => listed,
            None => {
                let cached = file.cached_at_path()?;
                let objects = self.ctx.store.objects();
                hashed = objects.checksum(&cached.object.key, [HASH_FORMAT]).await?;
                &hashed
            }
        };
        let metafile = PackwizMetafile {
            side: file.meta.side(),
            option,
            ..PackwizMetafile::new(&download.path, download.url.clone(), checksums)
        };
        let identified = self.identified.of(download);
        let metafile = as_listed_metafile(metafile, identified, checksums);
        let metafile = match &file.meta.name {
            Some(name) => named(metafile, name.clone()),
            None => metafile,
        };
        let preserve = file.meta.overwrite == Some(false);
        self.builder.add_metafile(
            &file.path,
            Some(file.metafile_name(identified)),
            &metafile,
            preserve,
        )?;

        Ok(())
    }

    async fn add_loose_file(&mut self, file: &TargetFile) -> Result<()> {
        let side = file.meta.side();
        if side != Side::Both && !self.marks_loose_files {
            bail!(
                "{} is for the {side} only, but a packwiz pack can only mark a download that way, so add `meta:download-url=` to the `use file` or `package`, or give the target `side=\"{side}\"`",
                file.declared_by
            );
        }

        if file.meta.optional.is_some() {
            bail!(
                "{} is optional, but a packwiz pack can only mark a download that way, so add `meta:download-url=` to the `use file` or `package`",
                file.declared_by
            );
        }

        let cached = file.cached_at_path()?;
        let hash = self
            .ctx
            .store
            .objects()
            .digest(&cached.object.key, HASH_FORMAT)
            .await?;

        let preserve = file.meta.overwrite == Some(false);
        let insertion = self.builder.add_file(cached.path.clone(), hash, preserve)?;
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

        files.extend(store_texts(self.ctx, self.builder.finish(header)?).await?);

        Ok(files)
    }
}
