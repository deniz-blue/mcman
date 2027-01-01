use async_trait::async_trait;
use mcman_io::location::Location;
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource},
    lockfile::{Entry, File},
    match_addon_source,
    package::{source::PinnedInput, ResolvedPackage},
    platform::{Platform, PlatformKind},
    version::exact_version,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext, error::ProviderError, fetched_this_run::FetchedThisRun, Resolved,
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
    pub this_run: &'a FetchedThisRun,
    pub parent: &'a TaskHandle,
}

impl ResolveContext<'_> {
    pub(crate) async fn pin_download(
        &self,
        request: &DownloadAddon,
    ) -> Result<DownloadAddon, ProviderError> {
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
}

#[async_trait]
pub trait ResolveAddon: Send + Sync {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError>;

    fn platforms_asked_about(&self, _platforms: &[Platform]) -> Vec<Platform> {
        Vec::new()
    }

    fn packages_from_lock(
        &self,
        entry: &Entry,
        _platforms: &[Platform],
    ) -> Option<Vec<ResolvedPackage>> {
        let downloads = entry.output.iter().map(File::download);
        let downloads: Option<Vec<DownloadAddon>> = downloads.collect();
        let inputs = downloads?.into_iter().map(PinnedInput::Download);

        Some(vec![ResolvedPackage::of_inputs(inputs.collect())])
    }
}

#[async_trait]
impl ResolveAddon for AddonSource {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        match_addon_source!(self, addon => addon.resolve(context).await)
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        match_addon_source!(self, addon => addon.platforms_asked_about(platforms))
    }

    fn packages_from_lock(
        &self,
        entry: &Entry,
        platforms: &[Platform],
    ) -> Option<Vec<ResolvedPackage>> {
        match_addon_source!(self, addon => addon.packages_from_lock(entry, platforms))
    }
}

fn exact(requested: &Option<String>) -> Option<&str> {
    exact_version(requested.as_deref())
}

fn loader_names(platforms: &[Platform]) -> impl Iterator<Item = Platform> + '_ {
    platforms
        .iter()
        .filter(|platform| !platform.accepts().is_empty())
        .map(|platform| Platform::unpinned(platform.kind))
}

fn written_platform(platforms: &[Platform], kind: PlatformKind) -> Option<Platform> {
    Platform::of_kind(platforms, kind).cloned()
}
