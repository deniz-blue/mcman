use mcman_api::curseforge::{
    CurseForgeClient, CurseForgeFile, CurseForgeProject, BUKKIT_PLUGINS_CLASS, MODS_CLASS,
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, version_request::VersionRequest,
    },
    package::{
        source::{curseforge::CurseForgeOrigin, download::Download},
        ResolvedPackage,
    },
    platform::{minecraft::MinecraftPlatform, Platform},
    project_kind::ProjectKind,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::{loaders_in_folder, mod_or_plugin_folder, modrinth::loaders_for, no_build},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &CurseForgeAddon,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<CurseForgeAddon>, ProviderError> {
    let api_key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
        ProviderError::NoCurseForgeKey {
            name: addon.project.clone(),
        }
    })?;
    let client =
        CurseForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.curseforge, api_key);
    let project = find_project(&client, &addon.project).await?;
    let request = VersionRequest::of(addon.version.as_deref());
    let file = match request.exact() {
        Some(id) => numbered_file(&client, &project, id).await?,
        None => latest_file(&client, &project, request, platforms, folder).await?,
    };

    let url = file
        .download_url
        .clone()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| ProviderError::CurseForgeDownloadNotAllowed {
            name: addon.project.clone(),
        })?;
    let checksums = file
        .sha1()
        .map(|digest| Checksums::new(ChecksumAlgorithm::Sha1, digest.to_owned()))
        .transpose()?;
    let download = DownloadAddon {
        url,
        path: RelativePath::parse(&file.file_name)?,
        checksums,
        size: Some(file.file_length),
    };
    let download = Download {
        curseforge: Some(CurseForgeOrigin {
            project_id: project.id,
            project_title: project.name,
            file_id: file.id,
        }),
        ..this_run.pin_download(ctx, &download, parent).await?
    };
    let resolved = CurseForgeAddon {
        project: addon.project.clone(),
        version: Some(file.id.to_string()),
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

pub async fn find_project(
    client: &CurseForgeClient,
    id_or_slug: &str,
) -> Result<CurseForgeProject, ProviderError> {
    let found = match id_or_slug.parse() {
        Ok(id) => client.project(id).await?,
        Err(_) => {
            let mut sharing_the_slug = client.projects_with_slug(id_or_slug).await?;
            sharing_the_slug.retain(|project| project.slug == id_or_slug);
            sharing_the_slug.sort_by_key(|project| project.class_id != Some(MODS_CLASS));
            sharing_the_slug.into_iter().next()
        }
    };

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "CurseForge project",
        name: id_or_slug.to_owned(),
    })
}

async fn numbered_file(
    client: &CurseForgeClient,
    project: &CurseForgeProject,
    id: &str,
) -> Result<CurseForgeFile, ProviderError> {
    let found = match id.parse() {
        Ok(file) => client.file(project.id, file).await?,
        Err(_) => None,
    };

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "CurseForge file id",
        name: format!("{} {id}", project.slug),
    })
}

async fn latest_file(
    client: &CurseForgeClient,
    project: &CurseForgeProject,
    request: VersionRequest<'_>,
    platforms: &[Platform],
    folder: &RelativePath,
) -> Result<CurseForgeFile, ProviderError> {
    let minecraft =
        MinecraftPlatform::version_in(platforms).ok_or(ProviderError::PlatformRequired)?;
    let none_for = |kind| {
        let way_out = "Move it to the folder its builds are for.";

        no_build(folder, kind, &project.slug, way_out)
    };
    let declared = loaders_for(platforms);
    let loaders = match project.class_id {
        Some(MODS_CLASS) => loaders_in_folder(folder, declared.clone())?,
        Some(BUKKIT_PLUGINS_CLASS) if mod_or_plugin_folder(folder) == Some(ProjectKind::Mod) => {
            return Err(none_for(ProjectKind::Mod));
        }
        _ => Vec::new(),
    };
    let narrowed_to = mod_or_plugin_folder(folder)
        .filter(|_| !loaders.is_empty() && loaders.len() < declared.len());
    let least_stable = match request {
        VersionRequest::Beta => 2,
        VersionRequest::Alpha => 3,
        VersionRequest::Release | VersionRequest::Exact(_) => 1,
    };

    client
        .files(project.id, minecraft)
        .await?
        .into_iter()
        .filter(|file| file.release_type <= least_stable)
        .filter(|file| {
            loaders.is_empty()
                || file.game_versions.iter().any(|listed| {
                    loaders
                        .iter()
                        .any(|loader| listed.eq_ignore_ascii_case(loader))
                })
        })
        .max_by_key(|file| file.id)
        .ok_or_else(|| match narrowed_to {
            Some(kind) => none_for(kind),
            None => ProviderError::NoMatchingVersion {
                requested: match request {
                    VersionRequest::Beta => "beta",
                    VersionRequest::Alpha => "alpha",
                    VersionRequest::Release | VersionRequest::Exact(_) => LATEST,
                }
                .to_owned(),
            },
        })
}
