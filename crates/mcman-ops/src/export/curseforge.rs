use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::PackageEntry,
    manifest::PackFormat,
    package::source::{curseforge::CurseForgeOrigin, download::Download},
};
use mcman_modpack::curseforge::{CurseForgeHeader, CurseForgeWriter};
use miette::{bail, Result};

use crate::export::{loaders::loader_versions, store_archive};
use crate::project::targets::SelectedTarget;
use mcman_check::target_file::TargetFile;
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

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
    target: SelectedTarget<'_, '_>,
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

        if let Some(origin) = origin {
            listed.push(origin);
        } else {
            if is_worth_reporting(file) {
                not_on_curseforge.push(file.path.clone());
            }
            overrides.push(file.cached_at_path()?);
        }
    }
    not_on_curseforge.sort();

    let header = header_of(target)?;
    let object = store_archive(ctx, move |objects, sink| {
        let mut writer = CurseForgeWriter::new(sink);
        for file in overrides {
            writer.add_override(file.into_override(objects)?)?;
        }
        for origin in listed {
            writer.add_project_file(origin.project_id, origin.file_id);
        }

        Ok(writer.finish(header)?)
    })
    .await?;

    Ok(CurseForgeExport {
        archive: ObjectFile {
            path: RelativePath::parse(&format!("{}.zip", target.locked.name))?,
            object,
            executable: false,
        },
        not_on_curseforge,
    })
}

fn header_of(target: SelectedTarget<'_, '_>) -> Result<CurseForgeHeader> {
    let meta = &target.declared.scope.meta;
    let Some(version) = meta.get("version") else {
        bail!("a CurseForge pack needs a version, so declare `meta version=\"…\"`");
    };
    let mut loaders = loader_versions(&target.locked.platforms, PackFormat::CurseForge)?;
    let Some(minecraft) = loaders.remove("minecraft") else {
        bail!("a CurseForge pack needs a Minecraft version, so declare `platform minecraft`");
    };

    Ok(CurseForgeHeader {
        name: meta.pack_name(&target.locked.name).to_owned(),
        version: version.clone(),
        author: meta.get("author").cloned().unwrap_or_default(),
        minecraft,
        mod_loaders: loaders
            .into_iter()
            .map(|(name, version)| format!("{name}-{version}"))
            .collect(),
    })
}
