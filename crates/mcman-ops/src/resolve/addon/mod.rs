use mcman_io::location::Location;
use mcman_model::{
    addons::AddonSource,
    package::{recipe::BuildRecipe, source::PinnedInput, ResolvedPackage},
    platform::Platform,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        artifacts::artifacts_of_selections, git::pin_git, FetchedThisRun, ProviderError, Resolved,
    },
};

pub mod curseforge;
pub mod download;
pub mod fabric;
pub mod github;
pub mod hangar;
pub mod jenkins;
pub mod local;
pub mod maven;
pub mod modrinth;
pub mod papermc;
mod select;
pub mod spigot;

pub async fn resolve_addon(
    ctx: &AppContext,
    manifest: &Location,
    addon: &AddonSource,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<AddonSource>, ProviderError> {
    match addon {
        AddonSource::Modrinth(inner) => Ok(modrinth::resolve(ctx, inner, platforms)
            .await?
            .map(AddonSource::Modrinth)),
        AddonSource::Download(inner) => Ok(download::resolve(ctx, inner, this_run, parent)
            .await?
            .map(AddonSource::Download)),
        AddonSource::Jenkins(inner) => Ok(jenkins::resolve(ctx, inner, this_run, parent)
            .await?
            .map(AddonSource::Jenkins)),
        AddonSource::Spigot(inner) => Ok(spigot::resolve(ctx, inner, platforms, this_run, parent)
            .await?
            .map(AddonSource::Spigot)),
        AddonSource::PaperMc(inner) => {
            Ok(papermc::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::PaperMc))
        }
        AddonSource::FabricLoader(inner) => {
            Ok(fabric::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::FabricLoader))
        }
        AddonSource::Hangar(inner) => Ok(hangar::resolve(ctx, inner, platforms, this_run, parent)
            .await?
            .map(AddonSource::Hangar)),
        AddonSource::GitHub(inner) => Ok(github::resolve(ctx, inner, this_run, parent)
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
        AddonSource::CurseForge(inner) => {
            Ok(curseforge::resolve(ctx, inner, platforms, this_run, parent)
                .await?
                .map(AddonSource::CurseForge))
        }
    }
}

fn exact(requested: &Option<String>) -> Option<&str> {
    requested
        .as_deref()
        .filter(|requested| *requested != LATEST)
}
