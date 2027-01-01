use mcman_io::relative_path::RelativePath;
use mcman_model::{addons::AddonSource, manifest::PackFormat, target::TargetEntry};
use mcman_modpack::curseforge::{CurseForgeHeader, CurseForgeManifestFile, CurseForgeWriter};
use miette::{bail, Result};

use crate::export::{loaders::loader_versions, store_archive};
use crate::project::targets::SelectedTarget;
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    context::AppContext,
    identified::{AddonDownload, IdentifiedFile, IdentifiedFiles},
    package_cache::object_file::ObjectFile,
};

// The folders CurseForge's launcher puts a listed file in, by the kind of project.
const LAUNCHER_FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];

pub struct CurseForgeExport {
    pub archive: ObjectFile,
    pub not_on_curseforge: Vec<RelativePath>,
}

pub fn needs_files(entry: &TargetEntry) -> bool {
    let Some(downloads) = entry.downloads_if_only_downloads() else {
        return true;
    };

    downloads.iter().enumerate().any(|(index, download)| {
        let installed_at = entry.directory.join(&download.path);
        let is_on_curseforge = matches!(
            entry.addon_of_output_file(index),
            Some(AddonSource::CurseForge(_))
        );

        !is_on_curseforge || !is_in_a_launcher_folder(&installed_at)
    })
}

fn is_in_a_launcher_folder(path: &RelativePath) -> bool {
    path.parent()
        .is_some_and(|folder| LAUNCHER_FOLDERS.contains(&folder.to_string().as_str()))
}

fn listable(file: &TargetFile) -> Option<AddonDownload<'_>> {
    file.addon_download().filter(|listed| {
        matches!(listed.addon, AddonSource::CurseForge(_)) && is_in_a_launcher_folder(&file.path)
    })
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
    let on_curseforge: Vec<_> = files.iter().filter_map(listable).collect();
    let identified = IdentifiedFiles::find(ctx, &on_curseforge).await?;

    for file in files {
        let found = listable(file).and_then(|file| identified.of(&file.download));

        if let Some(IdentifiedFile::CurseForge {
            project_id, file, ..
        }) = found
        {
            listed.push(CurseForgeManifestFile {
                project_id: *project_id,
                file_id: *file,
                required: true,
            });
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
        for file in listed {
            writer.add_project_file(file.project_id, file.file_id);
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
