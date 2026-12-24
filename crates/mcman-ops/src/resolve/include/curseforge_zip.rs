use std::collections::HashMap;

use mcman_api::curseforge::{CurseForgeClient, CurseForgeFile, CurseForgeMod};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    manifest::CurseForgeInclude,
    package::{
        archive::Archive,
        source::{curseforge::CurseForgeOrigin, download::Download},
        ResolvedPackage,
    },
};
use mcman_modpack::curseforge::{
    CurseForgeManifestFile, CurseForgeOverrideEntry, CurseForgePackError, CurseForgeReader,
};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;
use zip::ZipArchive;

use crate::{
    context::AppContext,
    resolve::{
        include::{curseforge::sha1_of, extracted, IncludedDownload},
        FetchedThisRun, ProviderError, Resolved,
    },
};

// CurseForge numbers its kinds of project: 12 is resource packs, 6552 shaders, 6945 data packs.
const FOLDERS_BY_CLASS: [(u64, &str); 3] = [
    (12, "resourcepacks"),
    (6552, "shaderpacks"),
    (6945, "datapacks"),
];

pub async fn resolve(
    ctx: &AppContext,
    manifest: &Location,
    include: &CurseForgeInclude,
    this_run: &FetchedThisRun,
) -> Result<Resolved<CurseForgeInclude>, ProviderError> {
    let location = manifest.join(&include.location.to_string())?;
    let (sha512, pack) = this_run
        .copy_into_store(ctx, &location, include.checksums.as_ref())
        .await?;
    let objects = ctx.store.objects().clone();
    let (files, overrides) = tokio::task::spawn_blocking(move || read_pack(&objects, &pack.key))
        .await
        .expect("reading a pack should not panic")?;
    let downloads = downloads_of(ctx, &include.location, &files).await?;
    let checksums = match include.checksums.clone() {
        Some(requested) => requested.merge(sha512),
        None => sha512,
    };

    let archive = Archive {
        location: include.location.clone(),
        checksums: checksums.clone(),
    };
    let overrides = overrides.into_iter().map(|entry| (entry.name, entry.path));
    let packages = downloads
        .into_iter()
        .map(ResolvedPackage::from)
        .chain(extracted(&archive, Side::Both, overrides))
        .collect();

    Ok(Resolved {
        resolved: CurseForgeInclude {
            location: include.location.clone(),
            checksums: Some(checksums),
        },
        packages,
        version_number: None,
    })
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
) -> Result<(Vec<CurseForgeManifestFile>, Vec<CurseForgeOverrideEntry>), ProviderError> {
    let archive = ZipArchive::new(objects.open(key)?).map_err(CurseForgePackError::Zip)?;
    let mut pack = CurseForgeReader::open(archive)?;
    let overrides = pack.override_entries()?;

    Ok((pack.manifest.files, overrides))
}

async fn downloads_of(
    ctx: &AppContext,
    pack: &Location,
    listed: &[CurseForgeManifestFile],
) -> Result<Vec<IncludedDownload>, ProviderError> {
    if listed.is_empty() {
        return Ok(Vec::new());
    }
    let api_key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
        ProviderError::NoCurseForgeKeyForPack {
            pack: pack.to_string(),
        }
    })?;
    let client =
        CurseForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.curseforge, api_key);

    let file_ids: Vec<u64> = listed.iter().map(|file| file.file_id).collect();
    let files: HashMap<u64, CurseForgeFile> = client
        .files_by_id(&file_ids)
        .await?
        .into_iter()
        .map(|file| (file.id, file))
        .collect();
    let project_ids: Vec<u64> = listed.iter().map(|file| file.project_id).collect();
    let projects: HashMap<u64, CurseForgeMod> = client
        .mods(&project_ids)
        .await?
        .into_iter()
        .map(|project| (project.id, project))
        .collect();

    listed
        .iter()
        .map(|listed| download_of(*listed, &files, &projects))
        .collect()
}

fn download_of(
    listed: CurseForgeManifestFile,
    files: &HashMap<u64, CurseForgeFile>,
    projects: &HashMap<u64, CurseForgeMod>,
) -> Result<IncludedDownload, ProviderError> {
    let project = projects
        .get(&listed.project_id)
        .ok_or_else(|| ProviderError::NotFound {
            kind: "CurseForge project",
            name: listed.project_id.to_string(),
        })?;
    let name = &project.slug;
    let file = files
        .get(&listed.file_id)
        .ok_or_else(|| ProviderError::NotFound {
            kind: "CurseForge file for",
            name: name.clone(),
        })?;
    let url = file
        .download_url
        .clone()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| ProviderError::CurseForgeDownloadNotAllowed { name: name.clone() })?;
    let folder = FOLDERS_BY_CLASS
        .iter()
        .find(|(class, _)| project.class_id == Some(*class))
        .map_or("mods", |(_, folder)| folder);

    Ok(IncludedDownload {
        download: Download {
            url,
            path: RelativePath::parse(&format!("{folder}/{}", file.file_name))?,
            checksums: sha1_of(file, name)?,
            size: Some(file.file_length),
            modrinth: None,
            curseforge: Some(CurseForgeOrigin {
                project_id: listed.project_id,
                project_title: Some(project.name.clone()),
                file_id: listed.file_id,
            }),
        },
        side: Side::Both,
    })
}
