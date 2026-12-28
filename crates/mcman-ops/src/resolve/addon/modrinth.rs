use std::collections::BTreeMap;

use async_trait::async_trait;
use mcman_api::{
    modrinth::{
        ModrinthClient, ModrinthFile, ModrinthProject, ModrinthProjectId, ModrinthVersion,
        ModrinthVersionQuery, ModrinthVersionType,
    },
    ApiError,
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        modrinth::{looks_like_version_id, ModrinthAddon},
        version_request::VersionRequest,
        AddonSource,
    },
    package::{
        source::{download::Download, modrinth::ModrinthOrigin, PinnedInput},
        ResolvedPackage,
    },
    platform::Platform,
    project_kind::ProjectKind,
    satisfies::LATEST,
};

use crate::{
    context::AppContext,
    resolve::{
        addon::{
            loaders_in_folder, mod_or_plugin_folder, no_build, ResolveAddon, ResolveContext,
            ResolvedAddon,
        },
        ProviderError, Resolved,
    },
};

#[async_trait]
impl ResolveAddon for ModrinthAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let (ctx, platforms, folder) = (context.ctx, context.platforms, context.folder);
        if platforms.is_empty() {
            return Err(ProviderError::PlatformRequired);
        }

        let client = ctx.modrinth();
        let request = self.version_request();
        let declared = loaders_for(platforms);
        let loaders = match &self.loader {
            Some(loader) => vec![loader.clone()],
            None => loaders_in_folder(folder, declared.clone())?,
        };
        let narrowed_to = mod_or_plugin_folder(folder)
            .filter(|_| self.loader.is_none() && loaders.len() < declared.len());
        let query = ModrinthVersionQuery {
            loaders: loaders.clone(),
            game_versions: match request {
                VersionRequest::Exact(_) => Vec::new(),
                _ => Platform::minecraft_version(platforms)
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
            },
            featured: None,
        };

        let versions = match pinned_by_id(ctx, &client, &self.id, request).await? {
            Some(version) => [version]
                .into_iter()
                .filter(|version| runs_on_any(version, &loaders))
                .collect(),
            None => client
                .versions(&ModrinthProjectId(self.id.clone()), &query)
                .await?
                .ok_or_else(|| ProviderError::NotFound {
                    kind: "Modrinth project",
                    name: self.id.clone(),
                })?,
        };

        let version = select_version(&versions, request).ok_or_else(|| match narrowed_to {
            Some(kind) => no_build(
                folder,
                kind,
                &self.id,
                "Set `loader=` to take another build.",
            ),
            None => ProviderError::NoMatchingVersion {
                requested: self.version.as_deref().unwrap_or(LATEST).to_owned(),
            },
        })?;

        if self.loader.is_none()
            && mod_or_plugin_folder(folder).is_none()
            && leaves_out_a_kind(version, &versions, request, &loaders)
        {
            return Err(ProviderError::ModOrPlugin {
                name: self.id.clone(),
            });
        }

        let files = select_files(version, &self.files)?;
        let project = ctx
            .modrinth_projects
            .project(&client, &version.project_id)
            .await?
            .ok_or_else(|| ProviderError::NotFound {
                kind: "Modrinth project",
                name: version.project_id.to_string(),
            })?;

        to_resolved(self, &project, version, &files)
    }
}

async fn pinned_by_id(
    ctx: &AppContext,
    client: &ModrinthClient,
    project: &str,
    request: VersionRequest<'_>,
) -> Result<Option<ModrinthVersion>, ApiError> {
    let Some(id) = request.exact().filter(|pin| looks_like_version_id(pin)) else {
        return Ok(None);
    };
    let Some(version) = ctx.modrinth_versions.version(client, id).await? else {
        return Ok(None);
    };
    let project = ctx
        .modrinth_projects
        .project(client, &ModrinthProjectId(project.to_owned()))
        .await?;

    Ok(project
        .is_some_and(|project| project.id == version.project_id)
        .then_some(version))
}

fn runs_on_any(version: &ModrinthVersion, loaders: &[String]) -> bool {
    loaders.is_empty()
        || version
            .loaders
            .iter()
            .any(|loader| loaders.contains(loader))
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
    request: VersionRequest<'_>,
) -> Option<&'a ModrinthVersion> {
    versions.iter().find(|version| answers(version, request))
}

fn answers(version: &ModrinthVersion, request: VersionRequest<'_>) -> bool {
    let floor = match request {
        VersionRequest::Release => ModrinthVersionType::Release,
        VersionRequest::Beta => ModrinthVersionType::Beta,
        VersionRequest::Alpha => ModrinthVersionType::Alpha,
        VersionRequest::Exact(requested) => {
            return version.version_number == requested || version.id.0 == requested;
        }
    };

    version.version_type.is_at_least(floor)
}

fn leaves_out_a_kind(
    chosen: &ModrinthVersion,
    versions: &[ModrinthVersion],
    request: VersionRequest<'_>,
    declared: &[String],
) -> bool {
    let kinds_of = |version: &ModrinthVersion| -> Vec<ProjectKind> {
        version
            .loaders
            .iter()
            .filter(|loader| declared.contains(loader))
            .filter_map(|loader| ProjectKind::of_loader(loader))
            .collect()
    };
    let covered = kinds_of(chosen);

    versions
        .iter()
        .filter(|version| answers(version, request))
        .flat_map(kinds_of)
        .any(|kind| !covered.contains(&kind))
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

fn to_resolved(
    addon: &ModrinthAddon,
    project: &ModrinthProject,
    version: &ModrinthVersion,
    files: &[&ModrinthFile],
) -> Result<ResolvedAddon, ProviderError> {
    let locked_version = match addon.version_request() {
        VersionRequest::Exact(requested) => requested.to_owned(),
        VersionRequest::Release | VersionRequest::Beta | VersionRequest::Alpha => {
            version.version_number.clone()
        }
    };
    let resolved = AddonSource::Modrinth(ModrinthAddon {
        id: addon.id.clone(),
        version: Some(locked_version),
        loader: addon.loader.clone(),
        files: addon.files.clone(),
    });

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
                curseforge: None,
            }))
        })
        .collect::<Result<_, ProviderError>>()?;

    Ok(Resolved {
        version_number: Some(version.version_number.clone()),
        ..Resolved::new(resolved, ResolvedPackage::of_inputs(downloads))
    })
}

fn origin_of(project: &ModrinthProject, version: &ModrinthVersion) -> ModrinthOrigin {
    ModrinthOrigin {
        project_id: project.id.to_string(),
        project_slug: Some(project.slug.clone()),
        project_title: project.title.clone(),
        version_id: version.id.to_string(),
    }
}
