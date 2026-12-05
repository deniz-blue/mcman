use std::collections::BTreeMap;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthFile, ModrinthProject, ModrinthProjectId, ModrinthVersion,
    ModrinthVersionQuery, ModrinthVersionType,
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::modrinth::{ModrinthAddon, ModrinthVersionRequest},
    package::{
        source::{download::Download, modrinth::ModrinthOrigin, PinnedInput},
        ResolvedPackage,
    },
    platform::{minecraft::MinecraftPlatform, Platform},
    satisfies::LATEST,
};

use crate::{
    context::AppContext,
    resolve::{ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &ModrinthAddon,
    platforms: &[Platform],
) -> Result<Resolved<ModrinthAddon>, ProviderError> {
    if platforms.is_empty() {
        return Err(ProviderError::PlatformRequired);
    }

    let client = ModrinthClient::new(ctx.cached_http.clone());
    let request = addon.version_request();
    let query = ModrinthVersionQuery {
        loaders: match &addon.loader {
            Some(loader) => vec![loader.clone()],
            None => loaders_for(platforms),
        },
        game_versions: match request {
            ModrinthVersionRequest::Exact(_) => Vec::new(),
            _ => MinecraftPlatform::version_in(platforms)
                .map(str::to_owned)
                .into_iter()
                .collect(),
        },
        featured: None,
    };

    let versions = client
        .versions(&ModrinthProjectId(addon.id.clone()), &query)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Modrinth project",
            name: addon.id.clone(),
        })?;

    let version =
        select_version(&versions, request).ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: addon.version.as_deref().unwrap_or(LATEST).to_owned(),
        })?;
    let files = select_files(version, &addon.files)?;
    let project = ctx
        .modrinth_projects
        .project(&client, &version.project_id)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Modrinth project",
            name: version.project_id.to_string(),
        })?;

    to_resolved(addon, &project, version, &files)
}

pub fn loaders_for(platforms: &[Platform]) -> Vec<String> {
    let mut loaders: Vec<String> = Vec::new();

    for platform in platforms {
        for name in platform.accepts() {
            if !loaders.iter().any(|loader| loader == name) {
                loaders.push((*name).to_owned());
            }
        }
    }

    loaders
}

pub fn select_version<'a>(
    versions: &'a [ModrinthVersion],
    request: ModrinthVersionRequest<'_>,
) -> Option<&'a ModrinthVersion> {
    let floor = match request {
        ModrinthVersionRequest::Release => ModrinthVersionType::Release,
        ModrinthVersionRequest::Beta => ModrinthVersionType::Beta,
        ModrinthVersionRequest::Alpha => ModrinthVersionType::Alpha,
        ModrinthVersionRequest::Exact(requested) => {
            return versions
                .iter()
                .find(|version| version.version_number == requested || version.id.0 == requested);
        }
    };

    versions
        .iter()
        .find(|version| version.version_type.is_at_least(floor))
}

pub fn select_files<'a>(
    version: &'a ModrinthVersion,
    wanted: &[String],
) -> Result<Vec<&'a ModrinthFile>, ProviderError> {
    if wanted.is_empty() {
        return Ok(version.primary_file().into_iter().collect());
    }

    wanted
        .iter()
        .map(|name| {
            version
                .files
                .iter()
                .find(|file| &file.filename == name)
                .ok_or_else(|| ProviderError::NoSuchFile { file: name.clone() })
        })
        .collect()
}

pub fn to_resolved(
    addon: &ModrinthAddon,
    project: &ModrinthProject,
    version: &ModrinthVersion,
    files: &[&ModrinthFile],
) -> Result<Resolved<ModrinthAddon>, ProviderError> {
    let locked_version = match addon.version_request() {
        ModrinthVersionRequest::Exact(requested) => requested.to_owned(),
        ModrinthVersionRequest::Release
        | ModrinthVersionRequest::Beta
        | ModrinthVersionRequest::Alpha => version.version_number.clone(),
    };
    let resolved = ModrinthAddon {
        id: addon.id.clone(),
        version: Some(locked_version),
        loader: addon.loader.clone(),
        files: addon.files.clone(),
    };

    let main_file = files
        .iter()
        .position(|file| file.primary)
        .unwrap_or_default();
    let downloads = files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let checksums = Checksums::try_from(BTreeMap::from([
                (ChecksumAlgorithm::Sha1, file.hashes.sha1.clone()),
                (ChecksumAlgorithm::Sha512, file.hashes.sha512.clone()),
            ]))?;

            Ok(PinnedInput::Download(Download {
                url: file.url.clone(),
                path: RelativePath::parse(&file.filename)?,
                checksums,
                size: Some(file.size),
                modrinth: (index == main_file).then(|| origin_of(project, version)),
            }))
        })
        .collect::<Result<_, ProviderError>>()?;

    Ok(Resolved::new(
        resolved,
        ResolvedPackage::of_inputs(downloads),
    ))
}

fn origin_of(project: &ModrinthProject, version: &ModrinthVersion) -> ModrinthOrigin {
    ModrinthOrigin {
        project_id: project.id.to_string(),
        project_slug: project.slug.clone(),
        project_title: project.title.clone(),
        version_id: version.id.to_string(),
    }
}
