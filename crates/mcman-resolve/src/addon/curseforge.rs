use async_trait::async_trait;
use mcman_api::curseforge::{
    CurseForgeClass, CurseForgeClient, CurseForgeFile, CurseForgeMod, CurseForgeReleaseType,
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{
        channel::Channel, curseforge::CurseForgeAddon, download::DownloadAddon,
        version_request::VersionRequest, AddonSource,
    },
    platform::{Platform, PlatformKind},
    project_kind::ProjectKind,
};

use crate::{
    addon::{loader_names, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

#[async_trait]
impl ResolveAddon for CurseForgeAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let lookup = CurseForgeLookup::new(context, self).await?;
        let file = lookup.file().await?;
        let request = lookup.download_of(&file)?;
        let download = context.pin_download(&request).await?;
        let resolved = AddonSource::CurseForge(Self {
            project: lookup.project.id.to_string(),
            version: Some(file.id.to_string()),
            channel: None,
        });

        Ok(ResolvedAddon::downloading(resolved, &download))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let request = self.version_request();
        if self.project_number().is_some() && matches!(request, VersionRequest::Exact(_)) {
            return Vec::new();
        }
        let mut asked_about: Vec<Platform> = loader_names(platforms).collect();
        if let VersionRequest::Latest(_) = request {
            asked_about.extend(written_platform(platforms, PlatformKind::Minecraft));
        }

        asked_about
    }
}

pub fn class_of(kind: ProjectKind) -> CurseForgeClass {
    match kind {
        ProjectKind::Mod => CurseForgeClass::Mods,
        ProjectKind::Plugin => CurseForgeClass::BukkitPlugins,
        ProjectKind::ResourcePack => CurseForgeClass::ResourcePacks,
        ProjectKind::Shader => CurseForgeClass::ShaderPacks,
        ProjectKind::DataPack => CurseForgeClass::DataPacks,
    }
}

pub async fn find_project(
    client: &CurseForgeClient,
    id_or_slug: &str,
    section: CurseForgeClass,
) -> Result<CurseForgeMod, ProviderError> {
    let found = client.mod_by_id_or_slug(id_or_slug, section).await?;

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "CurseForge project",
        name: id_or_slug.to_owned(),
    })
}

pub(crate) fn download_url_of(file: &CurseForgeFile, name: &str) -> Result<String, ProviderError> {
    let url = file.download_url.clone().filter(|url| !url.is_empty());

    url.ok_or_else(|| ProviderError::CurseForgeDownloadNotAllowed {
        name: name.to_owned(),
    })
}

impl ResolveContext<'_> {
    async fn curseforge_project(
        &self,
        client: &CurseForgeClient,
        written: &str,
    ) -> Result<CurseForgeMod, ProviderError> {
        let not_found = || ProviderError::NotFound {
            kind: "CurseForge project",
            name: written.to_owned(),
        };
        if let Ok(id) = written.parse() {
            return client.mod_by_id(id).await?.ok_or_else(not_found);
        }
        let mut found = client.mods_with_slug(written).await?;
        let declared = Platform::loaders(self.platforms);
        let loads = |kind: ProjectKind| match kind {
            ProjectKind::Mod | ProjectKind::Plugin => declared
                .iter()
                .any(|loader| ProjectKind::of_loader(loader) == Some(kind)),
            ProjectKind::ResourcePack | ProjectKind::Shader | ProjectKind::DataPack => true,
        };
        let kind_of = |project: &CurseForgeMod| {
            let class = project.class_id?;

            ProjectKind::ALL
                .into_iter()
                .find(|kind| class_of(*kind) == class)
        };
        if found.iter().any(|it| kind_of(it).is_some_and(loads)) {
            found.retain(|it| kind_of(it).is_some_and(loads));
        } else if found.iter().any(|it| kind_of(it).is_some()) {
            found.retain(|it| kind_of(it).is_some());
        }
        if found.len() > 1 {
            let named: Vec<String> = found
                .iter()
                .map(|it| {
                    let kind = kind_of(it).map_or("project", ProjectKind::name);

                    format!("{kind} {}", it.id)
                })
                .collect();

            return Err(ProviderError::AmbiguousSlug {
                name: written.to_owned(),
                projects: named.join(", "),
            });
        }

        found.pop().ok_or_else(not_found)
    }
}

struct CurseForgeLookup<'a> {
    context: &'a ResolveContext<'a>,
    addon: &'a CurseForgeAddon,
    client: CurseForgeClient,
    project: CurseForgeMod,
}

impl<'a> CurseForgeLookup<'a> {
    async fn new(
        context: &'a ResolveContext<'a>,
        addon: &'a CurseForgeAddon,
    ) -> Result<Self, ProviderError> {
        let client = context.app.curseforge();
        let client = client.ok_or_else(|| ProviderError::NoCurseForgeKey {
            name: addon.project.clone(),
        })?;
        let project = context.curseforge_project(&client, &addon.project).await?;

        Ok(Self {
            context,
            addon,
            client,
            project,
        })
    }

    async fn file(&self) -> Result<CurseForgeFile, ProviderError> {
        match self.addon.version_request() {
            VersionRequest::Exact(id) => self.numbered_file(id).await,
            VersionRequest::Latest(channel) => self.latest_file(channel).await,
        }
    }

    async fn numbered_file(&self, id: &str) -> Result<CurseForgeFile, ProviderError> {
        let found = match id.parse() {
            Ok(file) => self.client.file(self.project.id, file).await?,
            Err(_) => None,
        };

        found.ok_or_else(|| {
            ProviderError::NotFound {
                kind: "CurseForge file id",
                name: format!("{} {id}", self.project.slug),
            }
            .suggesting_channel(id)
        })
    }

    async fn latest_file(&self, channel: Channel) -> Result<CurseForgeFile, ProviderError> {
        let minecraft = self.context.minecraft_version()?;
        let loaders = self.loaders();
        let least_stable = release_type_of(channel);
        let runs = |file: &CurseForgeFile| {
            loaders.is_empty()
                || file.game_versions.iter().any(|listed| {
                    loaders
                        .iter()
                        .any(|loader| listed.eq_ignore_ascii_case(loader))
                })
        };
        let files = self
            .client
            .latest_files(self.project.id, Some(minecraft), None)
            .await?;

        files
            .into_iter()
            .filter(|file| u8::from(file.release_type) <= u8::from(least_stable))
            .filter(runs)
            .max_by_key(|file| file.id)
            .ok_or_else(|| ProviderError::NoMatchingVersion {
                requested: self.addon.version_request().label().to_owned(),
            })
    }

    fn loaders(&self) -> Vec<String> {
        match self.project.class_id {
            Some(CurseForgeClass::Mods) => Platform::loaders(self.context.platforms),
            _ => Vec::new(),
        }
    }

    fn download_of(&self, file: &CurseForgeFile) -> Result<DownloadAddon, ProviderError> {
        let url = download_url_of(file, &self.project.slug)?;

        Ok(DownloadAddon {
            url,
            path: RelativePath::parse(&file.file_name)?,
            checksums: checksums_of(file)?,
            size: Some(file.file_length),
        })
    }
}

pub fn checksums_of(file: &CurseForgeFile) -> Result<Option<Checksums>, ProviderError> {
    let sha1 = file
        .sha1()
        .map(|digest| Checksums::new(ChecksumAlgorithm::Sha1, digest.to_owned()));

    Ok(sha1.transpose()?)
}

pub fn release_type_of(channel: Channel) -> CurseForgeReleaseType {
    match channel {
        Channel::Release => CurseForgeReleaseType::Release,
        Channel::Beta => CurseForgeReleaseType::Beta,
        Channel::Alpha => CurseForgeReleaseType::Alpha,
    }
}
