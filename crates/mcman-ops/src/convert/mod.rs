use std::{
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
};

use mcman_io::{
    fs::{create_parent, write_atomically},
    location::Location,
};
use mcman_modpack::{packweave::MODPACK_JSON, packwiz::PACK_TOML, PackFormat};
use mcman_output::TaskReporter;
use miette::{bail, miette, Context, IntoDiagnostic, Result};
use zip::{write::FileOptions, ZipArchive, ZipWriter};

mod server_toml;

use server_toml::{is_a_network, server_toml_at, OldServer};

use crate::{
    context::AppContext,
    editing::{files_of_unpacked, pack_at, ModpackKind, PackFile, PACKS_THAT_OPEN},
    install::ignore_state_file,
    project::{exported_files, manifest_from_pack, ManifestFromPack, Project, LOOSE_FILES_FOLDERS},
};

pub const PACKS_THAT_CAN_BE_WRITTEN: &str = "x.mrpack, x.zip (CurseForge), \
    folder/pack.toml (packwiz), folder/modpack.json (packweave) or folder/mcman.kdl";

const PROJECT_MANIFEST: &str = "mcman.kdl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Project,
    Pack(PackFormat),
}

impl OutputFormat {
    pub fn of_output(output: &Path) -> Result<Self> {
        let name = output.file_name().and_then(|name| name.to_str());
        let extension = output.extension().and_then(|extension| extension.to_str());

        Ok(match (name.unwrap_or_default(), extension) {
            (PACK_TOML, _) => Self::Pack(PackFormat::Packwiz),
            (MODPACK_JSON, _) => Self::Pack(PackFormat::Packweave),
            (_, Some("mrpack")) => Self::Pack(PackFormat::Mrpack),
            (_, Some("zip")) => Self::Pack(PackFormat::CurseForge),
            (_, Some("kdl")) => Self::Project,
            _ => {
                return Err(miette!(
                    "`{}` does not say which format to write: name it {PACKS_THAT_CAN_BE_WRITTEN}",
                    output.display()
                ))
            }
        })
    }
}

pub enum PackSource {
    Local(PackFile),
    OldServer(PathBuf),
    Url(Location),
}

impl PackSource {
    pub fn parse(text: &str) -> Result<Self> {
        let location = Location::relative_to_working_directory(text)?;
        let Location::Path(path) = &location else {
            return Ok(Self::Url(location));
        };

        match (pack_at(path), server_toml_at(path)) {
            (Some(file), _) => Ok(Self::Local(file)),
            (None, Some(server)) => Ok(Self::OldServer(server)),
            (None, None) if is_a_network(path) => Err(miette!(
                "`{}` is a network: convert each server in it on its own",
                path.display()
            )),
            (None, None) => Err(miette!(
                "no pack at `{}`: it can be {PACKS_THAT_OPEN}, or an old server.toml",
                path.display()
            )),
        }
    }
}

#[derive(Debug, Default)]
pub struct Converted {
    pub ignored_state_file_in: Option<PathBuf>,
    pub not_carried: Vec<String>,
    pub filled_in: Vec<String>,
}

enum Readable {
    Pack(Location),
    OldServer(PathBuf),
}

pub async fn convert(
    ctx: &AppContext,
    source: &PackSource,
    output: &Path,
    reporter: &TaskReporter,
) -> Result<Converted> {
    let format = OutputFormat::of_output(output)?;
    if matches!(
        format,
        OutputFormat::Project | OutputFormat::Pack(PackFormat::Mrpack | PackFormat::CurseForge)
    ) {
        check_is_free(output)?;
    }
    let scratch = ctx.store.tmp()?;

    let readable = match source {
        PackSource::Url(location) => Readable::Pack(location.clone()),
        PackSource::OldServer(server) => Readable::OldServer(server.clone()),
        PackSource::Local(PackFile::Instance(config)) => {
            return Err(miette!(
                "`{}` is a Prism or MultiMC instance, and convert reads packs",
                config.parent().unwrap_or(Path::new(".")).display()
            ))
        }
        PackSource::Local(PackFile::Manifest(manifest)) => {
            let OutputFormat::Pack(format) = format else {
                bail!("`{}` is already a mcman project", manifest.display());
            };
            let manifest = std::path::absolute(manifest).into_diagnostic()?;
            let project = Project::load(manifest).await?;

            return export(ctx, project, format, output, reporter).await;
        }
        PackSource::Local(file) => Readable::Pack(as_includable(file, scratch.path())?),
    };

    match format {
        OutputFormat::Project => write_project(ctx, &readable, output, reporter).await,
        OutputFormat::Pack(format) => {
            let manifest = scratch.path().join(PROJECT_MANIFEST);
            let written = write_project(ctx, &readable, &manifest, reporter).await?;
            let project = Project::load(manifest).await?;
            export(ctx, project, format, output, reporter).await?;

            Ok(Converted {
                ignored_state_file_in: None,
                ..written
            })
        }
    }
}

pub(crate) fn check_is_free(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(miette!("`{}` already exists", path.display())),
        Err(_) => Ok(()),
    }
}

fn as_includable(file: &PackFile, scratch: &Path) -> Result<Location> {
    let path = std::path::absolute(file.path()).into_diagnostic()?;

    Ok(Location::Path(match file {
        PackFile::Unpacked(kind @ (ModpackKind::Mrpack | ModpackKind::CurseForge), _) => {
            let folder = path.parent().unwrap_or(Path::new("."));
            let archive = scratch.join("pack.zip");
            zip_up(folder, &files_of_unpacked(*kind, folder)?, &archive)?;

            archive
        }
        PackFile::Archive(ModpackKind::Packweave, _) => {
            let folder = scratch.join("packweave");
            let archive = File::open(&path).into_diagnostic()?;
            ZipArchive::new(archive)
                .into_diagnostic()?
                .extract(&folder)
                .into_diagnostic()
                .wrap_err_with(|| format!("could not unpack `{}`", path.display()))?;

            folder.join(MODPACK_JSON)
        }
        _ => path,
    }))
}

pub(crate) fn zip_up(folder: &Path, names: &[String], archive: &Path) -> Result<()> {
    let mut zip = ZipWriter::new(File::create(archive).into_diagnostic()?);
    for name in names {
        zip.start_file(name, FileOptions::default())
            .into_diagnostic()?;
        let mut file = File::open(folder.join(name)).into_diagnostic()?;
        std::io::copy(&mut file, &mut zip).into_diagnostic()?;
    }
    zip.finish().into_diagnostic()?;

    Ok(())
}

async fn write_project(
    ctx: &AppContext,
    source: &Readable,
    manifest: &Path,
    reporter: &TaskReporter,
) -> Result<Converted> {
    let manifest = std::path::absolute(manifest).into_diagnostic()?;
    for folder in LOOSE_FILES_FOLDERS {
        check_is_free(&manifest.with_file_name(folder))?;
    }

    let (text, converted) = match source {
        Readable::Pack(pack) => {
            let ManifestFromPack {
                manifest: text,
                loose_files,
            } = manifest_from_pack(
                ctx,
                &Location::Path(manifest.clone()),
                pack,
                &reporter.task("Reading"),
            )
            .await?;
            for file in &loose_files {
                let destination = manifest.with_file_name(file.path.as_path());
                create_parent(&destination).await?;
                ctx.store
                    .objects()
                    .copy_new(&file.object.key, &destination)
                    .await?;
            }

            (text, Converted::default())
        }
        Readable::OldServer(server) => {
            let server = OldServer::read(ctx, server).await?;
            for (path, bytes) in &server.files {
                let destination = manifest.with_file_name(path.as_path());
                create_parent(&destination).await?;
                write_atomically(&destination, bytes).await?;
            }
            let converted = Converted {
                not_carried: server.not_carried,
                filled_in: server.filled_in,
                ..Converted::default()
            };

            (server.manifest, converted)
        }
    };
    create_parent(&manifest).await?;
    write_atomically(&manifest, text.as_bytes()).await?;
    let gitignore = manifest.with_file_name(".gitignore");
    let ignored = ignore_state_file(&gitignore).await?;

    Ok(Converted {
        ignored_state_file_in: ignored.then_some(gitignore),
        ..converted
    })
}

async fn export(
    ctx: &AppContext,
    project: Project,
    format: PackFormat,
    output: &Path,
    reporter: &TaskReporter,
) -> Result<Converted> {
    let (project, target) = with_target(project, format, output)?;
    let exported = exported_files(ctx, &project, &target, reporter).await?;

    let folder = output.parent().unwrap_or(Path::new(""));
    let destinations: Vec<_> = match format {
        PackFormat::Mrpack | PackFormat::CurseForge => exported
            .iter()
            .map(|file| (file, output.to_owned()))
            .collect(),
        PackFormat::Packwiz | PackFormat::Packweave => exported
            .iter()
            .map(|file| (file, folder.join(file.path.as_path())))
            .collect(),
    };
    for (_, destination) in &destinations {
        check_is_free(destination)?;
    }

    for (file, destination) in destinations {
        create_parent(&destination).await?;
        ctx.store
            .objects()
            .copy_new(&file.object.key, &destination)
            .await?;
    }

    Ok(Converted::default())
}

fn type_name(format: PackFormat) -> &'static str {
    match format {
        PackFormat::Mrpack => "mrpack",
        PackFormat::CurseForge => "curseforge",
        PackFormat::Packwiz => "packwiz",
        PackFormat::Packweave => "packweave",
    }
}

fn with_target(project: Project, format: PackFormat, output: &Path) -> Result<(Project, String)> {
    let kind = type_name(format);
    let targets: BTreeMap<&str, bool> = project
        .flat
        .targets
        .iter()
        .map(|flat| {
            let target = &flat.target;

            (target.name.as_str(), target.kind.type_name() == kind)
        })
        .collect();
    let declared: Vec<&str> = targets
        .iter()
        .filter(|(_, is_of_the_format)| **is_of_the_format)
        .map(|(name, _)| *name)
        .collect();

    match declared[..] {
        [name] => {
            let name = name.to_owned();

            Ok((project, name))
        }
        [] => {
            let name = free_target_name(output, &targets);
            let text = format!(
                "{}\ntarget \"{name}\" type={kind}\n",
                project.source.inner()
            );
            let project = Project::from_text(project.manifest_path.clone(), text)?;

            Ok((project, name))
        }
        _ => Err(miette!(
            "`{}` has several {kind} targets ({}): `mcman build` the one you want",
            project.manifest_path.display(),
            declared.join(", ")
        )),
    }
}

fn free_target_name(output: &Path, taken: &BTreeMap<&str, bool>) -> String {
    let stem = output.file_stem().and_then(|stem| stem.to_str());
    let plain: String = stem
        .unwrap_or_default()
        .chars()
        .map(|character| match character {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => character,
            _ => '-',
        })
        .collect();
    let mut name = plain.trim_start_matches(['-', '_', '.']).to_owned();
    if name.is_empty() {
        name = "pack".to_owned();
    }
    while taken.contains_key(name.as_str()) {
        name.push_str("-converted");
    }

    name
}
