use async_trait::async_trait;
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource},
    package::source::download::Download,
    platform::{Platform, PlatformKind},
    project_kind::ProjectKind,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError, Resolved},
};

pub mod buildtools;
pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod forge;
pub mod github;
mod hangar;
mod installer;
pub mod jenkins;
pub mod local;
pub mod maven;
pub mod modrinth;
pub mod neoforge;
pub mod papermc;
mod select;
pub mod spigot;

pub type ResolvedAddon = Resolved<AddonSource>;

pub struct ResolveContext<'a> {
    pub app: &'a AppContext,
    pub manifest: &'a Location,
    pub platforms: &'a [Platform],
    pub folder: &'a RelativePath,
    pub this_run: &'a FetchedThisRun,
    pub parent: &'a TaskHandle,
}

impl ResolveContext<'_> {
    pub(crate) async fn pin_download(
        &self,
        request: &DownloadAddon,
    ) -> Result<Download, ProviderError> {
        self.this_run
            .pin_download(self.app, request, self.parent)
            .await
    }

    fn minecraft_version(&self) -> Result<&str, ProviderError> {
        Platform::minecraft_version(self.platforms).ok_or(ProviderError::PlatformRequired)
    }

    fn platform_version(&self, kind: PlatformKind) -> Option<&str> {
        exact(&Platform::of_kind(self.platforms, kind)?.version)
    }

    fn mod_or_plugin_folder(&self) -> Option<ProjectKind> {
        ProjectKind::mod_or_plugin_folder(&self.folder.to_string())
    }

    fn loaders_in_folder(&self) -> Result<Vec<String>, ProviderError> {
        let declared = Platform::loaders(self.platforms);
        let fitting = ProjectKind::loaders_fitting_folder(&self.folder.to_string(), &declared);

        match self.mod_or_plugin_folder() {
            Some(kind) if fitting.is_empty() && !declared.is_empty() => {
                Err(ProviderError::NoPlatformForFolder {
                    folder: self.folder.to_string(),
                    kind: kind.name(),
                    needed: match kind {
                        ProjectKind::Plugin => "plugin server",
                        _ => "mod loader",
                    },
                })
            }
            _ => Ok(fitting),
        }
    }

    fn narrowed_by_folder(&self, loaders: &[String]) -> Option<ProjectKind> {
        let left_some_out =
            !loaders.is_empty() && loaders.len() < Platform::loaders(self.platforms).len();

        self.mod_or_plugin_folder().filter(|_| left_some_out)
    }

    fn no_build(&self, kind: ProjectKind, name: &str, way_out: &'static str) -> ProviderError {
        ProviderError::NoBuildForFolder {
            folder: self.folder.to_string().into(),
            kind: kind.name(),
            name: name.into(),
            way_out,
        }
    }

    fn refuse_mods_folder(&self, name: &str, way_out: &'static str) -> Result<(), ProviderError> {
        match self.mod_or_plugin_folder() {
            Some(ProjectKind::Mod) => Err(self.no_build(ProjectKind::Mod, name, way_out)),
            _ => Ok(()),
        }
    }
}

#[async_trait]
pub trait ResolveAddon: Send + Sync {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError>;
}

#[async_trait]
impl ResolveAddon for AddonSource {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let addon: &dyn ResolveAddon = match self {
            Self::Modrinth(inner) => inner,
            Self::Download(inner) => inner,
            Self::Jenkins(inner) => inner,
            Self::BuildTools(inner) => inner,
            Self::PaperMc(inner) => inner,
            Self::Fabric(inner) => inner,
            Self::NeoForge(inner) => inner,
            Self::Forge(inner) => inner,
            Self::Hangar(inner) => inner,
            Self::Spigot(inner) => inner,
            Self::GitHub(inner) => inner,
            Self::Maven(inner) => inner,
            Self::File(inner) => inner,
            Self::Folder(inner) => inner,
            Self::Git(inner) => inner,
            Self::CurseForge(inner) => inner,
        };

        addon.resolve(context).await
    }
}

pub async fn resolve_addon(
    app: &AppContext,
    manifest: &Location,
    addon: &AddonSource,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedAddon, ProviderError> {
    let context = ResolveContext {
        app,
        manifest,
        platforms,
        folder,
        this_run,
        parent,
    };

    addon.resolve(&context).await
}

fn exact(requested: &Option<String>) -> Option<&str> {
    requested
        .as_deref()
        .filter(|requested| *requested != LATEST)
}
