use std::{future::Future, sync::Arc};

use futures::future::{join_all, OptionFuture};
use mcman_kdl::Spanned;
use mcman_model::{
    flat::FlatTarget,
    manifest::EntryNodeKind,
    platform::{Platform, PlatformKind},
    version::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    error::{ProviderError, ResolveError},
    resolved_once::{ResolvedOnce, SharedResult},
    reuse::NewlyResolved,
    targets::ResolveRun,
};

use crate::platform::latest::latest_forge;
use crate::platform::latest::latest_neoforge;
use latest::{latest_fabric_loader, latest_minecraft_release, latest_quilt_loader};

pub(super) mod latest;

type PlatformKey = (Platform, Option<String>);

type TargetPlatforms = Result<Vec<Platform>, Vec<Arc<ResolveError>>>;

pub(super) async fn resolve_platforms<'a>(
    run: &ResolveRun<'a>,
    targets: &[&'a FlatTarget],
) -> (Vec<TargetPlatforms>, usize) {
    let mut once = ResolvedOnce::default();
    let minecraft: Vec<Option<&Spanned<Platform>>> = targets
        .iter()
        .map(|target| {
            let mut declared = target.scope.platforms.iter();

            declared.find(|platform| platform.value.kind == PlatformKind::Minecraft)
        })
        .collect();
    for (target, declared) in targets.iter().zip(&minecraft) {
        if let Some(declared) = declared.filter(|declared| declared.value.needs_lookup()) {
            once.declare((declared.value.clone(), None), target.target.name.as_str());
        }
    }
    let minecraft = join_all(minecraft.into_iter().map(|declared| {
        OptionFuture::from(
            declared.map(|declared| run.locked_or_resolved_platform(&once, declared, None)),
        )
    }))
    .await;
    let pinned: Vec<Result<Option<Platform>, Arc<ResolveError>>> = minecraft
        .into_iter()
        .map(|attempt| match attempt.transpose() {
            Err(_) if !run.reuse.resolves() => Ok(None),
            pinned => pinned,
        })
        .collect();

    for (target, pinned) in targets.iter().zip(&pinned) {
        let Ok(pinned) = pinned else {
            continue;
        };
        for declared in &target.scope.platforms {
            let platform = &declared.value;
            let is_pinned = platform.kind == PlatformKind::Minecraft && pinned.is_some();
            if !is_pinned && platform.needs_lookup() {
                let version = pinned.as_ref().and_then(|pinned| pinned.version.clone());
                once.declare((platform.clone(), version), target.target.name.as_str());
            }
        }
    }
    let platforms = join_all(targets.iter().zip(pinned).map(|(target, pinned)| {
        let once = &once;
        async move {
            let pinned = pinned.map_err(|error| vec![error])?;
            let attempts =
                join_all(target.scope.platforms.iter().map(|declared| {
                    run.locked_or_resolved_platform(once, declared, pinned.as_ref())
                }));
            let mut platforms = Vec::new();
            let mut errors = Vec::new();
            for attempt in attempts.await {
                match attempt {
                    Ok(platform) => platforms.push(platform),
                    Err(error) => errors.push(error),
                }
            }

            if errors.is_empty() {
                Ok(platforms)
            } else {
                Err(errors)
            }
        }
    }))
    .await;

    (platforms, once.count_never_resolved())
}

impl<'a> ResolveRun<'a> {
    async fn locked_or_resolved_platform(
        &self,
        once: &ResolvedOnce<'a, PlatformKey, Platform>,
        declared: &Spanned<Platform>,
        minecraft: Option<&Platform>,
    ) -> SharedResult<Platform> {
        let written = &declared.value;
        if let (PlatformKind::Minecraft, Some(pinned)) = (written.kind, minecraft) {
            return Ok(pinned.clone());
        }
        if !written.needs_lookup() {
            return Ok(written.clone());
        }
        let version = minecraft.and_then(|minecraft| minecraft.version.as_deref());
        let asked_about = version.map(|version| Platform {
            version: Some(version.to_owned()),
            ..Platform::unpinned(PlatformKind::Minecraft)
        });
        let held = self.held.platform(written, asked_about.as_slice());
        if let Some(locked) = self.reuse.held(written, held.as_ref()) {
            return Ok(locked);
        }
        let key = (written.clone(), version.map(str::to_owned));
        let result = once.resolve(&key, &self.limit, |users| async move {
            let task = self.task(written.type_name(), users);
            let label = EntryNodeKind::Platform.label(written);
            let resolve = async |_: &TaskHandle| -> Result<_, ProviderError> {
                let resolved = resolve_platform(self.app, written, version).await?;
                let shown_as = match resolved.pinned_version() {
                    Some(version) => format!("{} {version}", resolved.type_name()),
                    None => resolved.type_name().to_owned(),
                };

                Ok(NewlyResolved {
                    resolved,
                    shown_as,
                    size: None,
                })
            };

            self.reuse
                .resolve_new(task, label, declared.span, resolve)
                .await
        });

        result.await
    }
}

async fn resolve_platform(
    ctx: &AppContext,
    platform: &Platform,
    minecraft: Option<&str>,
) -> Result<Platform, ProviderError> {
    let required_minecraft = || minecraft.ok_or(ProviderError::PlatformRequired);
    let http = &ctx.http;

    let requested = platform.version.as_deref();
    let version = match platform.kind {
        PlatformKind::Minecraft => {
            pin_version(requested, || latest_minecraft_release(http)).await?
        }
        PlatformKind::Fabric => pin_version(requested, || latest_fabric_loader(http)).await?,
        PlatformKind::Quilt => pin_version(requested, || latest_quilt_loader(http)).await?,
        PlatformKind::NeoForge => {
            pin_version(requested, || async {
                latest_neoforge(ctx, required_minecraft()?).await
            })
            .await?
        }
        PlatformKind::Forge => {
            pin_version(requested, || async {
                latest_forge(ctx, required_minecraft()?).await
            })
            .await?
        }
        // TODO: resolve `latest` in the build, api and proxy version fields once something reads them.
        PlatformKind::Bukkit
        | PlatformKind::Spigot
        | PlatformKind::Paper
        | PlatformKind::Purpur
        | PlatformKind::Folia
        | PlatformKind::Sponge
        | PlatformKind::Velocity
        | PlatformKind::BungeeCord => return Ok(platform.clone()),
    };

    Ok(Platform {
        version: Some(version),
        ..platform.clone()
    })
}

async fn pin_version<F>(
    requested: Option<&str>,
    latest: impl FnOnce() -> F,
) -> Result<String, ProviderError>
where
    F: Future<Output = Result<String, ProviderError>>,
{
    match requested {
        None | Some(LATEST) => latest().await,
        Some(version) => Ok(version.to_owned()),
    }
}
