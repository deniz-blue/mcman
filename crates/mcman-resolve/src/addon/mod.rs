use async_trait::async_trait;
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource},
    match_addon_source,
    package::source::download::Download,
    platform::{Platform, PlatformKind},
    project_kind::ProjectKind,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    addon::folder_on_platforms::FolderOnPlatforms, context::AppContext, error::ProviderError,
    fetched_this_run::FetchedThisRun, Resolved,
};

pub mod buildtools;
pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod folder_on_platforms;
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

    pub fn folder_on_platforms(&self) -> FolderOnPlatforms {
        FolderOnPlatforms {
            platforms: self.platforms.to_vec(),
            folder: self.folder.clone(),
        }
    }

    fn refuse_mods_folder(&self, name: &str, way_out: &'static str) -> Result<(), ProviderError> {
        let here = self.folder_on_platforms();

        match here.mod_or_plugin_folder() {
            Some(ProjectKind::Mod) => Err(here.no_build(ProjectKind::Mod, name, way_out)),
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
        match_addon_source!(self, addon => addon.resolve(context).await)
    }
}

fn exact(requested: &Option<String>) -> Option<&str> {
    requested
        .as_deref()
        .filter(|requested| *requested != LATEST)
}
