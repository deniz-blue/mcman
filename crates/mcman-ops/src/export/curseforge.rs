use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

use mcman_io::{fs::FsError, relative_path::RelativePath};
use mcman_model::{
    lockfile::{LockedTarget, PackageEntry},
    manifest::PackFormat,
    package::source::{curseforge::CurseForgeOrigin, download::Download},
};
use mcman_modpack::curseforge::{CurseForgeHeader, CurseForgeOverride, CurseForgeWriter};
use mcman_store::{ObjectStore, StoredObject};
use miette::{bail, Result};

use crate::{
    context::AppContext, export::loaders::loader_versions, package_cache::ObjectFile,
    target_file::TargetFile,
};

// The folders CurseForge's launcher puts a listed file in, by the kind of project.
const LAUNCHER_FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];

pub struct CurseForgeExport {
    pub archive: ObjectFile,
    pub not_on_curseforge: Vec<RelativePath>,
}

pub fn needs_files(entry: &PackageEntry<'_>) -> bool {
    match entry.package.plain_downloads() {
        Some(downloads) => downloads
            .into_iter()
            .any(|download| listed_as(&entry.directory.join(&download.path), download).is_none()),
        None => true,
    }
}

fn listed_as(path: &RelativePath, download: &Download) -> Option<CurseForgeOrigin> {
    let folder = path.parent()?.to_string();

    download
        .curseforge
        .clone()
        .filter(|_| LAUNCHER_FOLDERS.contains(&folder.as_str()))
}

fn is_worth_reporting(file: &TargetFile) -> bool {
    file.contents.download().is_some() || file.path.to_string().ends_with(".jar")
}

pub async fn export(
    ctx: &AppContext,
    target: &LockedTarget,
    files: &[TargetFile],
) -> Result<CurseForgeExport> {
    let mut listed = Vec::new();
    let mut overrides = Vec::new();
    let mut not_on_curseforge = Vec::new();

    for file in files {
        let origin = file
            .contents
            .download()
            .and_then(|download| listed_as(&file.path, download));

        match origin {
            Some(origin) => listed.push(origin),
            None => {
                if is_worth_reporting(file) {
                    not_on_curseforge.push(file.path.clone());
                }
                overrides.push(file.cached_at_path()?);
            }
        }
    }
    not_on_curseforge.sort();

    let object = store(ctx, header_of(target)?, listed, overrides).await?;

    Ok(CurseForgeExport {
        archive: ObjectFile {
            path: RelativePath::parse(&format!("{}.zip", target.name))?,
            object,
            executable: false,
        },
        not_on_curseforge,
    })
}

fn header_of(target: &LockedTarget) -> Result<CurseForgeHeader> {
    let Some(version) = target.meta.get("version") else {
        bail!("a CurseForge pack needs a version, so declare `meta version=\"…\"`");
    };
    let mut loaders = loader_versions(&target.platforms, PackFormat::CurseForge)?;
    let Some(minecraft) = loaders.remove("minecraft") else {
        bail!("a CurseForge pack needs a Minecraft version, so declare `platform minecraft`");
    };

    Ok(CurseForgeHeader {
        name: target.meta.pack_name(&target.name).to_owned(),
        version: version.clone(),
        author: target.meta.get("author").cloned().unwrap_or_default(),
        minecraft,
        mod_loaders: loaders
            .into_iter()
            .map(|(name, version)| format!("{name}-{version}"))
            .collect(),
    })
}

async fn store(
    ctx: &AppContext,
    header: CurseForgeHeader,
    listed: Vec<CurseForgeOrigin>,
    overrides: Vec<ObjectFile>,
) -> Result<StoredObject> {
    let directory = ctx.store.tmp()?;
    let archive = directory.path().join("pack.zip");
    let objects = ctx.store.objects().clone();
    let written = archive.clone();
    tokio::task::spawn_blocking(move || {
        write_archive(&objects, &written, listed, overrides, header)
    })
    .await
    .expect("writing a CurseForge pack should not panic")?;

    Ok(ctx.store.objects().put(&archive).await?)
}

fn write_archive(
    objects: &ObjectStore,
    path: &Path,
    listed: Vec<CurseForgeOrigin>,
    overrides: Vec<ObjectFile>,
    header: CurseForgeHeader,
) -> Result<()> {
    let file = File::create(path).map_err(FsError::wrap("could not create", path))?;
    let mut writer = CurseForgeWriter::new(BufWriter::new(file));

    for file in overrides {
        writer.add_override(CurseForgeOverride {
            path: file.path,
            contents: objects.open(&file.object.key)?,
            executable: file.executable,
        })?;
    }

    for origin in listed {
        writer.add_project_file(origin.project_id, origin.file_id);
    }

    writer
        .finish(header)?
        .flush()
        .map_err(FsError::wrap("could not write to", path))?;

    Ok(())
}
