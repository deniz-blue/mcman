use async_trait::async_trait;
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource},
    package::{
        recipe::BuildRecipe,
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
    platform::Platform,
    project_kind::ProjectKind,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        artifacts::artifacts_of_selections, git::pin_git, FetchedThisRun, ProviderError, Resolved,
    },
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
    pub ctx: &'a AppContext,
    pub manifest: &'a Location,
    pub platforms: &'a [Platform],
    pub folder: &'a RelativePath,
    pub this_run: &'a FetchedThisRun,
    pub parent: &'a TaskHandle,
}

impl ResolveContext<'_> {
    async fn pin_download(&self, request: &DownloadAddon) -> Result<Download, ProviderError> {
        self.this_run
            .pin_download(self.ctx, request, self.parent)
            .await
    }
}

#[async_trait]
pub trait ResolveAddon: Send + Sync {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError>;
}

pub async fn resolve_addon(
    ctx: &AppContext,
    manifest: &Location,
    addon: &AddonSource,
    platforms: &[Platform],
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedAddon, ProviderError> {
    let context = ResolveContext {
        ctx,
        manifest,
        platforms,
        folder,
        this_run,
        parent,
    };

    match addon {
        AddonSource::Modrinth(inner) => inner.resolve(&context).await,
        AddonSource::Download(inner) => Ok(download::resolve(ctx, inner, this_run, parent)
            .await?
            .map(AddonSource::Download)),
        AddonSource::Jenkins(inner) => Ok(jenkins::resolve(ctx, inner, folder, this_run, parent)
            .await?
            .map(AddonSource::Jenkins)),
        AddonSource::BuildTools(inner) => {
            Ok(buildtools::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::BuildTools))
        }
        AddonSource::PaperMc(inner) => {
            Ok(papermc::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::PaperMc))
        }
        AddonSource::Fabric(inner) => Ok(fabric::resolve(ctx, inner, platforms, this_run, parent)
            .await?
            .map(AddonSource::Fabric)),
        AddonSource::NeoForge(inner) => {
            Ok(neoforge::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::NeoForge))
        }
        AddonSource::Forge(inner) => Ok(forge::resolve(ctx, inner, platforms, this_run, parent)
            .await?
            .map(AddonSource::Forge)),
        AddonSource::Hangar(inner) => inner.resolve(&context).await,
        AddonSource::Spigot(inner) => Ok(spigot::resolve(ctx, inner, folder, this_run, parent)
            .await?
            .map(AddonSource::Spigot)),
        AddonSource::GitHub(inner) => Ok(github::resolve(ctx, inner, folder, this_run, parent)
            .await?
            .map(AddonSource::GitHub)),
        AddonSource::Maven(inner) => Ok(maven::resolve(ctx, inner, this_run, parent)
            .await?
            .map(AddonSource::Maven)),
        AddonSource::File(inner) => Ok(local::resolve_file(ctx, manifest, inner, this_run)
            .await?
            .map(AddonSource::File)),
        AddonSource::Folder(inner) => Ok(local::resolve_folder(ctx, manifest, inner, this_run)
            .await?
            .map(AddonSource::Folder)),
        AddonSource::Git(inner) => {
            let inputs = vec![PinnedInput::Git(pin_git(inner).await?)];
            let artifacts = artifacts_of_selections(ctx, &inputs, false, &[]).await?;
            let checkout = ResolvedPackage {
                inputs,
                recipe: BuildRecipe {
                    build: None,
                    artifacts,
                },
                ..ResolvedPackage::default()
            };

            Ok(Resolved::new(addon.clone(), checkout))
        }
        AddonSource::CurseForge(inner) => Ok(curseforge::resolve(
            ctx, inner, platforms, folder, this_run, parent,
        )
        .await?
        .map(AddonSource::CurseForge)),
    }
}

fn exact(requested: &Option<String>) -> Option<&str> {
    requested
        .as_deref()
        .filter(|requested| *requested != LATEST)
}

fn mod_or_plugin_folder(folder: &RelativePath) -> Option<ProjectKind> {
    ProjectKind::mod_or_plugin_folder(&folder.to_string())
}

pub(crate) fn loaders_in_folder(
    folder: &RelativePath,
    declared: Vec<String>,
) -> Result<Vec<String>, ProviderError> {
    let Some(kind) = mod_or_plugin_folder(folder) else {
        return Ok(declared);
    };
    let fitting: Vec<String> = declared
        .iter()
        .filter(|loader| ProjectKind::of_loader(loader).is_none_or(|of| of == kind))
        .cloned()
        .collect();

    if fitting.is_empty() && !declared.is_empty() {
        return Err(ProviderError::NoPlatformForFolder {
            folder: folder.to_string(),
            kind: kind.name(),
            needed: match kind {
                ProjectKind::Plugin => "plugin server",
                _ => "mod loader",
            },
        });
    }

    Ok(fitting)
}

fn no_build(
    folder: &RelativePath,
    kind: ProjectKind,
    name: &str,
    way_out: &'static str,
) -> ProviderError {
    ProviderError::NoBuildForFolder {
        folder: folder.to_string().into(),
        kind: kind.name(),
        name: name.into(),
        way_out,
    }
}
