use std::collections::HashMap;

use mcman_api::curseforge::{CurseForgeClass, CurseForgeFile, CurseForgeMod};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource},
    lockfile::File,
};
use mcman_modpack::curseforge::{
    CurseForgeManifestFile, CurseForgeOverrideEntry, CurseForgeReader,
};
use mcman_store::{ObjectKey, ObjectStore};
use mcman_types::Side;

use crate::{
    addon::ResolveContext,
    context::AppContext,
    error::ProviderError,
    include::{curseforge::sha1_of, from_pack, store_pack, NamedPack, ReadPack},
};

pub(super) async fn read(
    context: &ResolveContext<'_>,
    pack: &NamedPack,
) -> Result<ReadPack, ProviderError> {
    let (key, archive) = store_pack(context, pack).await?;
    let objects = context.app.store.objects().clone();
    let (listed, overrides) = tokio::task::spawn_blocking(move || read_pack(&objects, &key))
        .await
        .expect("reading a pack should not panic")?;
    let mut files = downloads_of(context.app, &pack.location, &listed).await?;

    let overrides = overrides.into_iter().map(|entry| (entry.name, entry.path));
    files.extend(from_pack(Side::Both, overrides));

    Ok(ReadPack {
        pack: vec![archive],
        files,
    })
}

fn read_pack(
    objects: &ObjectStore,
    key: &ObjectKey,
) -> Result<(Vec<CurseForgeManifestFile>, Vec<CurseForgeOverrideEntry>), ProviderError> {
    let mut pack = CurseForgeReader::open(objects.open(key)?)?;
    let overrides = pack.override_entries()?;

    Ok((pack.manifest.files, overrides))
}

async fn downloads_of(
    ctx: &AppContext,
    pack: &Location,
    listed: &[CurseForgeManifestFile],
) -> Result<Vec<File>, ProviderError> {
    if listed.is_empty() {
        return Ok(Vec::new());
    }
    let client = ctx
        .curseforge()
        .ok_or_else(|| ProviderError::NoCurseForgeKeyForPack {
            pack: pack.to_string(),
        })?;

    let file_ids: Vec<u64> = listed.iter().map(|file| file.file_id).collect();
    let files = client.files_by_id(&file_ids).await?;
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
) -> Result<File, ProviderError> {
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
    let folder = match project.class_id {
        Some(CurseForgeClass::ResourcePacks) => "resourcepacks",
        Some(CurseForgeClass::ShaderPacks) => "shaderpacks",
        Some(CurseForgeClass::DataPacks) => "datapacks",
        _ => "mods",
    };
    let path = RelativePath::parse(&format!("{folder}/{}", file.file_name))?;

    Ok(File {
        url: file.download_url.clone().filter(|url| !url.is_empty()),
        checksums: Some(sha1_of(file, name)?),
        size: Some(file.file_length),
        addon: Some(AddonSource::CurseForge(CurseForgeAddon {
            project: project.id.to_string(),
            version: Some(listed.file_id.to_string()),
            channel: None,
        })),
        ..File::at(path)
    })
}
