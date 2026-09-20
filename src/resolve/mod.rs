use std::path::{Path, PathBuf};

use futures::{stream, StreamExt, TryStreamExt};

use crate::{
    addons::{Addon, Platform},
    core::{kdl::Spanned, location::Location, AppContext, CONCURRENCY},
    lockfile::{Locked, LockedPlatform, LockedTarget},
    manifest::Include,
    modpack::Side,
    output::{format_bytes, TaskHandle, RESOLVED, SKIPPED},
    plan::TargetPlan,
    providers::{
        download::Downloads, modrinth::Modrinth, mrpack, packwiz, AddonResolver, ProviderError,
        Resolved,
    },
};

mod error;

pub use error::ResolveError;

pub async fn resolve_addon(
    ctx: &AppContext,
    addon: &Spanned<Addon>,
    platforms: &[Platform],
    task: &TaskHandle,
) -> Result<Resolved<Addon>, ResolveError> {
    let result = match &addon.value {
        Addon::Modrinth(inner) => Modrinth::new(ctx.cached_http.clone())
            .resolve(inner, platforms, task)
            .await
            .map(|resolved| resolved.map(Addon::Modrinth)),
        Addon::Download(inner) => Downloads
            .resolve(inner, platforms, task)
            .await
            .map(|resolved| resolved.map(Addon::Download)),
        other => Err(ProviderError::Unsupported {
            type_name: other.type_name(),
        }),
    };

    result.map_err(|source| ResolveError::of(&addon.value, addon.span, source))
}

pub async fn resolve_include(
    ctx: &AppContext,
    manifest: &Location,
    include: &Spanned<Include>,
    side: Option<Side>,
    task: &TaskHandle,
) -> Result<Resolved<Include>, ResolveError> {
    let result = match &include.value {
        Include::Mrpack(inner) => mrpack::resolve(ctx, manifest, inner, side)
            .await
            .map(|resolved| resolved.map(Include::Mrpack)),
        Include::Packwiz(inner) => packwiz::resolve(ctx, manifest, inner, task)
            .await
            .map(|resolved| resolved.map(Include::Packwiz)),
    };

    result.map_err(|source| ResolveError::of(&include.value, include.span, source))
}

pub async fn resolve_target(
    ctx: &AppContext,
    manifest: &Location,
    target: &TargetPlan,
    locked: Option<&LockedTarget>,
    task: &TaskHandle,
) -> Result<LockedTarget, ResolveError> {
    let platforms: Vec<Platform> = target
        .platforms
        .iter()
        .map(|platform| platform.value.clone())
        .collect();
    let side = target.target.kind.side();

    let root = PathBuf::new();

    let runtimes = stream::iter(&target.runtimes)
        .map(|runtime| async {
            let name = format!("runtime {}", runtime.value);
            let unit = task.task(name.clone());
            let held =
                locked.and_then(|locked| find_locked(&locked.runtimes, &runtime.value, &root));

            if let Some(held) = held {
                unit.finish(SKIPPED, name, String::new());
                return Ok(held.clone());
            }

            let resolved = resolve_addon(ctx, runtime, &platforms, &unit).await?;
            unit.finish(RESOLVED, name, total_size(&resolved));

            Ok(lock(&runtime.value, resolved, root.clone()))
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    let placed: Vec<_> = target
        .directories
        .iter()
        .flat_map(|directory| {
            let path = directory.path.clone().unwrap_or_default();
            directory
                .addons
                .iter()
                .map(move |addon| (addon, path.clone()))
        })
        .collect();

    let addons = stream::iter(placed)
        .map(|(addon, path)| async {
            let name = format!("use {}", addon.value);
            let unit = task.task(name.clone());
            let held = locked.and_then(|locked| find_locked(&locked.addons, &addon.value, &path));

            if let Some(held) = held {
                unit.finish(SKIPPED, name, String::new());
                return Ok(held.clone());
            }

            let resolved = resolve_addon(ctx, addon, &platforms, &unit).await?;
            unit.finish(RESOLVED, name, total_size(&resolved));

            Ok(lock(&addon.value, resolved, path))
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    let includes = stream::iter(&target.includes)
        .map(|include| async {
            let name = format!("include {}", include.value);
            let unit = task.task(name.clone());
            let held =
                locked.and_then(|locked| find_locked(&locked.includes, &include.value, &root));

            if let Some(held) = held {
                unit.finish(SKIPPED, name, String::new());
                return Ok(held.clone());
            }

            let resolved = resolve_include(ctx, manifest, include, side, &unit).await?;
            unit.finish(RESOLVED, name, total_size(&resolved));

            Ok(lock(&include.value, resolved, root.clone()))
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    let packages = locked
        .map(|locked| locked.packages.clone())
        .unwrap_or_default();

    Ok(LockedTarget {
        name: target.target.name.clone(),
        path: target.target.path.clone().unwrap_or_else(|| ".".into()),
        kind: target.target.kind,
        platforms: platforms
            .into_iter()
            .map(|platform| LockedPlatform {
                requested: platform.clone(),
                resolved: platform,
            })
            .collect(),
        runtimes,
        addons,
        includes,
        packages,
        meta: target.meta.clone(),
    })
}

fn total_size<D>(resolved: &Resolved<D>) -> String {
    let stored: u64 = resolved
        .artifacts
        .iter()
        .map(|artifact| artifact.size)
        .sum();
    let declared: u64 = resolved
        .package
        .downloads()
        .filter_map(|download| download.size)
        .sum();

    match stored + declared {
        0 => String::new(),
        total => format_bytes(total),
    }
}

fn find_locked<'a, D: PartialEq>(
    entries: &'a [Locked<D>],
    requested: &D,
    directory: &Path,
) -> Option<&'a Locked<D>> {
    entries
        .iter()
        .find(|entry| &entry.requested == requested && entry.directory == directory)
}

fn lock<D: Clone>(requested: &D, resolved: Resolved<D>, directory: PathBuf) -> Locked<D> {
    Locked {
        requested: requested.clone(),
        resolved: resolved.resolved,
        directory,
        package: resolved.package,
        artifacts: resolved.artifacts,
    }
}
