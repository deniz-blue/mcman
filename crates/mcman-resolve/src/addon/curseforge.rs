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
    package::{
        source::{curseforge::CurseForgeOrigin, download::Download},
        ResolvedPackage,
    },
    platform::Platform,
    project_kind::ProjectKind,
};

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for CurseForgeAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let lookup = CurseForgeLookup::new(context, self).await?;
        let file = lookup.file().await?;
        let request = lookup.download_of(&file)?;
        let origin = CurseForgeOrigin {
            project_id: lookup.project.id,
            project_title: Some(lookup.project.name).filter(|name| !name.is_empty()),
            file_id: file.id,
        };
        let download = Download {
            curseforge: Some(origin),
            ..context.pin_download(&request).await?
        };
        let resolved = AddonSource::CurseForge(Self {
            project: self.project.clone(),
            version: Some(file.id.to_string()),
            channel: None,
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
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
        let declared = Platform::loaders(context.platforms);
        let kind = ProjectKind::in_folder(&context.folder.to_string(), &declared);
        let project = find_project(&client, &addon.project, class_of(kind)).await?;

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
        let loaders = self.loaders()?;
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
            .ok_or_else(|| self.none_fits(&loaders))
    }

    fn loaders(&self) -> Result<Vec<String>, ProviderError> {
        let here = self.context.folder_on_platforms();

        match self.project.class_id {
            Some(CurseForgeClass::Mods) => here.loaders_in_folder(),
            Some(CurseForgeClass::BukkitPlugins)
                if here.mod_or_plugin_folder() == Some(ProjectKind::Mod) =>
            {
                Err(self.no_build(ProjectKind::Mod))
            }
            _ => Ok(Vec::new()),
        }
    }

    fn no_build(&self, kind: ProjectKind) -> ProviderError {
        let way_out = "Move it to the folder its builds are for.";

        let here = self.context.folder_on_platforms();

        here.no_build(kind, &self.project.slug, way_out)
    }

    fn none_fits(&self, loaders: &[String]) -> ProviderError {
        let here = self.context.folder_on_platforms();

        if let Some(kind) = here.narrowed_by_folder(loaders) {
            return self.no_build(kind);
        }

        ProviderError::NoMatchingVersion {
            requested: self.addon.version_request().label().to_owned(),
        }
    }

    fn download_of(&self, file: &CurseForgeFile) -> Result<DownloadAddon, ProviderError> {
        let url = download_url_of(file, &self.project.slug)?;
        let checksums = file
            .sha1()
            .map(|digest| Checksums::new(ChecksumAlgorithm::Sha1, digest.to_owned()))
            .transpose()?;

        Ok(DownloadAddon {
            url,
            path: RelativePath::parse(&file.file_name)?,
            checksums,
            size: Some(file.file_length),
        })
    }
}

pub fn release_type_of(channel: Channel) -> CurseForgeReleaseType {
    match channel {
        Channel::Release => CurseForgeReleaseType::Release,
        Channel::Beta => CurseForgeReleaseType::Beta,
        Channel::Alpha => CurseForgeReleaseType::Alpha,
    }
}
