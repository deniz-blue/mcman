use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
};

use mcman_edit::{Entry, EntryKind, FileChange, PackDocument};
use mcman_model::{addons::AddonSource, lockfile::lockfile_path};
use mcman_modpack::PackFormat;
use mcman_output::TaskReporter;
use mcman_types::Side;
use miette::{bail, miette, Context, IntoDiagnostic, Result};
use zip::ZipArchive;

use crate::{
    context::AppContext,
    convert::{check_is_free, convert, zip_up, OutputFormat, PackSource},
    editing::{
        modpack_files::{files_of_unpacked, ModpackKind},
        open::{files_of_packwiz, folder_of, open_document, PackFile},
        plan_save, write_pack,
    },
    project::local_sources,
};

fn format_of(file: &PackFile) -> Option<OutputFormat> {
    Some(match file {
        PackFile::Manifest(_) => OutputFormat::Project,
        PackFile::Packwiz(_) => OutputFormat::Pack(PackFormat::Packwiz),
        PackFile::Unpacked(kind, _) | PackFile::Archive(kind, _) => {
            OutputFormat::Pack(match kind {
                ModpackKind::Mrpack => PackFormat::Mrpack,
                ModpackKind::CurseForge => PackFormat::CurseForge,
                ModpackKind::Packweave => PackFormat::Packweave,
            })
        }
        PackFile::Instance(_) => return None,
    })
}

pub async fn save_as(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
    output: &Path,
    reporter: &TaskReporter,
) -> Result<()> {
    if !document.can_be_saved_as() {
        bail!("this {} can't be saved as a pack", file.format_name());
    }
    let format = OutputFormat::of_output(output)?;
    let scratch = ctx.store.tmp()?;
    let folder = scratch.path().join("pack");
    let copy = edited_copy(ctx, file, document, &folder).await?;

    if Some(format) != format_of(file) {
        convert(ctx, &PackSource::Local(copy), output, reporter).await?;

        return Ok(());
    }

    match format {
        OutputFormat::Pack(PackFormat::Mrpack | PackFormat::CurseForge) => {
            copy_new(copy.path(), output)
        }
        OutputFormat::Project if is_in_the_same_folder(file.path(), output)? => {
            copy_new(copy.path(), output)
        }
        _ => {
            let target = output.parent().unwrap_or(Path::new(""));
            let moves: Vec<(PathBuf, PathBuf)> = files_under(&folder)?
                .into_iter()
                .map(|name| {
                    let from = folder.join(&name);
                    let to = match from == copy.path() {
                        true => output.to_owned(),
                        false => target.join(&name),
                    };

                    (from, to)
                })
                .collect();
            for (_, to) in &moves {
                check_is_free(to)?;
            }

            moves.iter().try_for_each(|(from, to)| copy_new(from, to))
        }
    }
}

pub fn left_behind_by_saving_as(
    file: &PackFile,
    document: &dyn PackDocument,
    output: &Path,
) -> Result<Vec<String>> {
    let format = OutputFormat::of_output(output)?;
    let mut left = Vec::new();

    if let PackFile::Manifest(manifest) = file {
        if format == OutputFormat::Project && !is_in_the_same_folder(manifest, output)? {
            let outside = local_sources(manifest)?.outside;
            left.extend(
                outside
                    .into_iter()
                    .map(|path| format!("{} is outside the project", path.display())),
            );
        }
    }
    if Some(format) == format_of(file) {
        return Ok(left);
    }

    let entries = every_entry(document.entries());
    let addons = || {
        entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::Addon)
    };
    if matches!(file, PackFile::Manifest(_)) {
        let targets = document.header().targets;
        if targets.len() > 1 {
            let names: Vec<&str> = targets.iter().map(|target| target.name.as_str()).collect();
            left.push(format!("only one target goes in, of {}", names.join(", ")));
        }
        left.push("folders, groups and comments of mcman.kdl".to_owned());
        left.push("version choices are fixed at what builds now".to_owned());
    } else {
        left.push(format!("fields and files only {} has", file.format_name()));
    }
    if format != OutputFormat::Pack(PackFormat::Packweave) {
        for entry in addons().filter(|entry| entry.is_disabled) {
            left.push(format!("{} is turned off, and will be on", entry.name));
        }
    }
    if format == OutputFormat::Pack(PackFormat::CurseForge) {
        let from_elsewhere = addons()
            .filter(|entry| !matches!(entry.addon, Some(AddonSource::CurseForge(_))))
            .count();
        if from_elsewhere > 0 {
            left.push(format!(
                "downloads that are not from CurseForge go in as files in overrides: {from_elsewhere}"
            ));
        }
        for entry in addons() {
            let side = entry.side.own.or(entry.side.inherited);
            if let Some(side @ (Side::Client | Side::Server)) = side {
                left.push(format!("{} is for the {side} only", entry.name));
            }
        }
    }

    Ok(left)
}

fn is_in_the_same_folder(one: &Path, other: &Path) -> Result<bool> {
    let folder = |path: &Path| std::path::absolute(folder_of(path)).into_diagnostic();

    Ok(folder(one)? == folder(other)?)
}

fn every_entry(entries: Vec<Entry>) -> Vec<Entry> {
    entries
        .into_iter()
        .flat_map(|mut entry| {
            let children = std::mem::take(&mut entry.children);

            std::iter::once(entry).chain(every_entry(children))
        })
        .collect()
}

async fn edited_copy(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
    folder: &Path,
) -> Result<PackFile> {
    fs::create_dir_all(folder).into_diagnostic()?;
    let copy = copy_of(file, folder)?;
    let changes = document.changes();
    if changes.is_empty() {
        return Ok(copy);
    }

    let moved = changes
        .into_iter()
        .map(|change| {
            let path = match file {
                PackFile::Manifest(manifest) if change.path == *manifest => copy.path().to_owned(),
                _ => copy.contents_root().join(
                    change
                        .path
                        .strip_prefix(file.contents_root())
                        .into_diagnostic()?,
                ),
            };

            Ok(FileChange { path, ..change })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut copied = open_document(&copy)?;
    copied.replay(&moved).into_diagnostic()?;
    let plan = plan_save(ctx, &copy, copied.as_ref()).await?;
    write_pack(&copy, &plan.changes).await?;

    Ok(copy)
}

fn copy_of(file: &PackFile, folder: &Path) -> Result<PackFile> {
    let root = folder_of(file.path());
    let copy_files = |names: &[String]| {
        names
            .iter()
            .try_for_each(|name| copy_new(&root.join(name), &folder.join(name)))
    };

    Ok(match file {
        PackFile::Manifest(manifest) => {
            let copy = folder.join("mcman.kdl");
            copy_new(manifest, &copy)?;
            let lockfile = lockfile_path(manifest);
            if lockfile.is_file() {
                copy_new(&lockfile, &lockfile_path(&copy))?;
            }
            let sources = local_sources(manifest)?.inside;
            for source in sources {
                copy_tree(&root.join(&source), &folder.join(&source))?;
            }

            PackFile::Manifest(copy)
        }
        PackFile::Packwiz(pack_toml) => {
            copy_files(&files_of_packwiz(root)?)?;

            PackFile::Packwiz(folder.join(pack_toml.file_name().unwrap_or_default()))
        }
        PackFile::Unpacked(kind, manifest) => {
            let names = files_of_unpacked(*kind, root)?;
            match kind {
                ModpackKind::Packweave => {
                    copy_files(&names)?;

                    PackFile::Unpacked(*kind, folder.join(kind.manifest_name()))
                }
                ModpackKind::Mrpack | ModpackKind::CurseForge => {
                    let archive = folder.join(archive_name(*kind));
                    zip_up(root, &names, &archive)
                        .wrap_err_with(|| format!("could not pack `{}`", manifest.display()))?;

                    PackFile::Archive(*kind, archive)
                }
            }
        }
        PackFile::Archive(ModpackKind::Packweave, path) => {
            let archive = fs::File::open(path).into_diagnostic()?;
            ZipArchive::new(archive)
                .into_diagnostic()?
                .extract(folder)
                .into_diagnostic()?;

            PackFile::Unpacked(
                ModpackKind::Packweave,
                folder.join(ModpackKind::Packweave.manifest_name()),
            )
        }
        PackFile::Archive(kind, path) => {
            let copy = folder.join(archive_name(*kind));
            copy_new(path, &copy)?;

            PackFile::Archive(*kind, copy)
        }
        PackFile::Instance(_) => return Err(miette!("an instance can't be copied as a pack")),
    })
}

fn archive_name(kind: ModpackKind) -> &'static str {
    match kind {
        ModpackKind::CurseForge => "pack.zip",
        ModpackKind::Mrpack | ModpackKind::Packweave => "pack.mrpack",
    }
}

fn copy_new(from: &Path, to: &Path) -> Result<()> {
    let failed = || format!("could not write `{}`", to.display());
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)
            .into_diagnostic()
            .wrap_err_with(failed)?;
    }
    let mut source = fs::File::open(from)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not read `{}`", from.display()))?;
    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .into_diagnostic()
        .wrap_err_with(failed)?;
    std::io::copy(&mut source, &mut destination)
        .into_diagnostic()
        .wrap_err_with(failed)?;

    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return match from.is_file() && !to.exists() {
            true => copy_new(from, to),
            false => Ok(()),
        };
    }
    for entry in fs::read_dir(from).into_diagnostic()? {
        let name = entry.into_diagnostic()?.file_name();
        copy_tree(&from.join(&name), &to.join(&name))?;
    }

    Ok(())
}

fn files_under(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_diagnostic()? {
        let entry = entry.into_diagnostic()?;
        let name = PathBuf::from(entry.file_name());
        if entry.file_type().into_diagnostic()?.is_dir() {
            let inside = files_under(&entry.path())?;
            found.extend(inside.into_iter().map(|path| name.join(path)));
        } else {
            found.push(name);
        }
    }

    Ok(found)
}
