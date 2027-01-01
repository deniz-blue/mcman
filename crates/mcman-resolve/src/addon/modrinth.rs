use std::collections::BTreeMap;

use async_trait::async_trait;
use mcman_api::{
    modrinth::{
        ModrinthClient, ModrinthFile, ModrinthProjectId, ModrinthVersion, ModrinthVersionQuery,
        ModrinthVersionType,
    },
    ApiError,
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        channel::Channel,
        download::DownloadAddon,
        modrinth::{looks_like_version_id, ModrinthAddon},
        version_request::VersionRequest,
        AddonSource,
    },
    lockfile::File,
    platform::{Platform, PlatformKind},
    project_kind::ProjectKind,
    version::exact_version,
};

use crate::{
    addon::{loader_names, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    context::AppContext,
    error::ProviderError,
    modrinth_updates::UpdateFilters,
};

#[async_trait]
impl ResolveAddon for ModrinthAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let lookup = ModrinthLookup::new(context.app, self, context.platforms).await?;
        let version = lookup.chosen_version().await?;

        lookup.resolved(&version).await
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let mut asked_about: Vec<Platform> = match self.loader {
            Some(_) => Vec::new(),
            None => loader_names(platforms).collect(),
        };
        if let VersionRequest::Latest(_) = self.version_request() {
            asked_about.extend(written_platform(platforms, PlatformKind::Minecraft));
        }

        asked_about
    }
}

pub struct ModrinthLookup<'a> {
    app: &'a AppContext,
    addon: &'a ModrinthAddon,
    platforms: &'a [Platform],
    client: ModrinthClient,
    loaders: Vec<String>,
}

impl<'a> ModrinthLookup<'a> {
    pub async fn new(
        app: &'a AppContext,
        addon: &'a ModrinthAddon,
        platforms: &'a [Platform],
    ) -> Result<Self, ProviderError> {
        if platforms.is_empty() {
            return Err(ProviderError::PlatformRequired);
        }
        let client = app.modrinth();
        let project = ModrinthProjectId(addon.id.clone());
        let written = addon.loader.as_deref();
        let loaders = app
            .modrinth_projects
            .loaders_to_filter_by(&client, &project, written, Platform::loaders(platforms))
            .await?;

        Ok(Self {
            app,
            addon,
            platforms,
            client,
            loaders,
        })
    }

    pub async fn chosen_version(&self) -> Result<ModrinthVersion, ProviderError> {
        let mut versions = self.versions().await?;
        let position = self.position_of_pick(&versions)?;

        Ok(versions.swap_remove(position))
    }

    pub(crate) fn client(&self) -> &ModrinthClient {
        &self.client
    }

    pub(crate) fn update_filters(
        &self,
        held: &ModrinthVersion,
        follows_latest: bool,
    ) -> UpdateFilters {
        let least_stable = if follows_latest {
            version_type_of(self.addon.channel.unwrap_or_default())
        } else {
            held.version_type
        };
        let minecraft = Platform::minecraft_version(self.platforms);

        UpdateFilters {
            loaders: self.loaders.clone(),
            minecraft: minecraft.map(str::to_owned),
            least_stable,
        }
    }

    async fn versions(&self) -> Result<Vec<ModrinthVersion>, ProviderError> {
        if let Some(version) = self.pinned_by_id().await? {
            let runs = self.loaders.is_empty()
                || version
                    .loaders
                    .iter()
                    .any(|loader| self.loaders.contains(loader));

            return Ok(runs.then_some(version).into_iter().collect());
        }
        let project = ModrinthProjectId(self.addon.id.clone());
        let published = self.client.versions(&project, &self.query()).await?;

        published.ok_or_else(|| no_such_project(self.addon.id.clone()))
    }

    async fn pinned_by_id(&self) -> Result<Option<ModrinthVersion>, ApiError> {
        let written = exact_version(self.addon.version.as_deref());
        let Some(id) = written.filter(|pin| looks_like_version_id(pin)) else {
            return Ok(None);
        };
        let app = self.app;
        let Some(version) = app.modrinth_versions.version(&self.client, id).await? else {
            return Ok(None);
        };
        let project = ModrinthProjectId(self.addon.id.clone());
        let project = app
            .modrinth_projects
            .project(&self.client, &project)
            .await?;

        Ok(project
            .is_some_and(|project| project.id == version.project_id)
            .then_some(version))
    }

    fn query(&self) -> ModrinthVersionQuery {
        let minecraft = Platform::minecraft_version(self.platforms);
        let game_versions = match self.addon.version_request() {
            VersionRequest::Exact(_) => Vec::new(),
            VersionRequest::Latest(_) => minecraft.map(str::to_owned).into_iter().collect(),
        };

        ModrinthVersionQuery {
            loaders: self.loaders.clone(),
            game_versions,
            featured: None,
        }
    }

    fn position_of_pick(&self, versions: &[ModrinthVersion]) -> Result<usize, ProviderError> {
        let request = self.addon.version_request();
        let position = versions
            .iter()
            .position(|version| answers(version, request))
            .ok_or_else(|| self.none_fits())?;
        if self.addon.loader.is_none()
            && leaves_out_a_kind(&versions[position], versions, request, &self.loaders)
        {
            return Err(ProviderError::ModOrPlugin {
                name: self.addon.id.clone(),
            });
        }

        Ok(position)
    }

    fn none_fits(&self) -> ProviderError {
        let error = ProviderError::NoMatchingVersion {
            requested: self.addon.version_request().label().to_owned(),
        };

        match self.addon.version.as_deref() {
            Some(written) => error.suggesting_channel(written),
            None => error,
        }
    }

    async fn resolved(&self, version: &ModrinthVersion) -> Result<ResolvedAddon, ProviderError> {
        let mut files = select_files(version, &self.addon.files)?;
        files.sort_by_key(|file| !file.primary);
        let locked = match self.addon.version_request() {
            VersionRequest::Exact(requested) => requested.to_owned(),
            VersionRequest::Latest(_) => version.version_number.clone(),
        };
        let resolved = AddonSource::Modrinth(ModrinthAddon {
            version: Some(locked),
            channel: None,
            ..self.addon.clone()
        });
        Ok(ResolvedAddon {
            version_number: Some(version.version_number.clone()),
            ..ResolvedAddon::new(resolved, output_of(&files)?)
        })
    }
}

fn no_such_project(name: String) -> ProviderError {
    ProviderError::NotFound {
        kind: "Modrinth project",
        name,
    }
}

pub fn select_version<'a>(
    versions: &'a [ModrinthVersion],
    request: VersionRequest<'_>,
) -> Option<&'a ModrinthVersion> {
    versions.iter().find(|version| answers(version, request))
}

pub fn version_type_of(channel: Channel) -> ModrinthVersionType {
    match channel {
        Channel::Release => ModrinthVersionType::Release,
        Channel::Beta => ModrinthVersionType::Beta,
        Channel::Alpha => ModrinthVersionType::Alpha,
    }
}

fn answers(version: &ModrinthVersion, request: VersionRequest<'_>) -> bool {
    match request {
        VersionRequest::Latest(channel) => {
            version.version_type.is_at_least(version_type_of(channel))
        }
        VersionRequest::Exact(requested) => {
            version.version_number == requested || version.id.0 == requested
        }
    }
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

fn select_files<'a>(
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

fn output_of(files: &[&ModrinthFile]) -> Result<Vec<File>, ProviderError> {
    files
        .iter()
        .map(|file| {
            let checksums = Checksums::try_from(BTreeMap::from([
                (ChecksumAlgorithm::Sha1, file.hashes.sha1.clone()),
                (ChecksumAlgorithm::Sha512, file.hashes.sha512.clone()),
            ]))?;

            Ok(File::from(&DownloadAddon {
                url: file.url.clone(),
                path: RelativePath::parse(&file.filename)?,
                checksums: Some(checksums),
                size: Some(file.size),
            }))
        })
        .collect()
}
