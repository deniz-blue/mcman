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
        curseforge::CurseForgeAddon, download::DownloadAddon, version_request::VersionRequest,
        AddonSource,
    },
    package::{
        source::{curseforge::CurseForgeOrigin, download::Download},
        ResolvedPackage,
    },
    project_kind::ProjectKind,
    satisfies::LATEST,
};

use crate::resolve::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    ProviderError, Resolved,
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
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }
}

pub async fn find_project(
    client: &CurseForgeClient,
    id_or_slug: &str,
) -> Result<CurseForgeMod, ProviderError> {
    let found = client.mod_by_id_or_slug(id_or_slug).await?;

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "CurseForge project",
        name: id_or_slug.to_owned(),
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
        let project = find_project(&client, &addon.project).await?;

        Ok(Self {
            context,
            addon,
            client,
            project,
        })
    }

    async fn file(&self) -> Result<CurseForgeFile, ProviderError> {
        let request = VersionRequest::of(self.addon.version.as_deref());

        match request.exact() {
            Some(id) => self.numbered_file(id).await,
            None => self.latest_file(request).await,
        }
    }

    async fn numbered_file(&self, id: &str) -> Result<CurseForgeFile, ProviderError> {
        let found = match id.parse() {
            Ok(file) => self.client.file(self.project.id, file).await?,
            Err(_) => None,
        };

        found.ok_or_else(|| ProviderError::NotFound {
            kind: "CurseForge file id",
            name: format!("{} {id}", self.project.slug),
        })
    }

    async fn latest_file(
        &self,
        request: VersionRequest<'_>,
    ) -> Result<CurseForgeFile, ProviderError> {
        let minecraft = self.context.minecraft_version()?;
        let loaders = self.loaders()?;
        let least_stable = match request {
            VersionRequest::Beta => CurseForgeReleaseType::Beta,
            VersionRequest::Alpha => CurseForgeReleaseType::Alpha,
            VersionRequest::Release | VersionRequest::Exact(_) => CurseForgeReleaseType::Release,
        };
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
            .ok_or_else(|| self.none_fits(request, &loaders))
    }

    fn loaders(&self) -> Result<Vec<String>, ProviderError> {
        match self.project.class_id {
            Some(CurseForgeClass::Mods) => self.context.loaders_in_folder(),
            Some(CurseForgeClass::BukkitPlugins)
                if self.context.mod_or_plugin_folder() == Some(ProjectKind::Mod) =>
            {
                Err(self.no_build(ProjectKind::Mod))
            }
            _ => Ok(Vec::new()),
        }
    }

    fn no_build(&self, kind: ProjectKind) -> ProviderError {
        let way_out = "Move it to the folder its builds are for.";

        self.context.no_build(kind, &self.project.slug, way_out)
    }

    fn none_fits(&self, request: VersionRequest<'_>, loaders: &[String]) -> ProviderError {
        if let Some(kind) = self.context.narrowed_by_folder(loaders) {
            return self.no_build(kind);
        }
        let requested = match request {
            VersionRequest::Beta => "beta",
            VersionRequest::Alpha => "alpha",
            VersionRequest::Release | VersionRequest::Exact(_) => LATEST,
        };

        ProviderError::NoMatchingVersion {
            requested: requested.to_owned(),
        }
    }

    fn download_of(&self, file: &CurseForgeFile) -> Result<DownloadAddon, ProviderError> {
        let url = file.download_url.clone().filter(|url| !url.is_empty());
        let url = url.ok_or_else(|| ProviderError::CurseForgeDownloadNotAllowed {
            name: self.addon.project.clone(),
        })?;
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
