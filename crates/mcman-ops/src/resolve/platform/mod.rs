use std::future::Future;

use mcman_kdl::Spanned;
use mcman_model::{
    manifest::EntryKind,
    platform::{
        fabric::FabricPlatform, forge::ForgePlatform, minecraft::MinecraftPlatform,
        neoforge::NeoForgePlatform, quilt::QuiltPlatform, Platform,
    },
    satisfies::{Satisfies, LATEST},
};
use mcman_output::TaskHandle;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    concurrency::join_at_most,
    context::{AppContext, CONCURRENCY},
    resolve::{reuse::TargetRows, LockfileReuse, ProviderError, ResolveError},
};

use latest::{
    latest_fabric_loader, latest_forge, latest_minecraft_release, latest_neoforge,
    latest_quilt_loader,
};

mod latest;

pub(super) async fn resolve_platforms(
    ctx: &AppContext,
    requested: &[Spanned<Platform>],
    held: &[Platform],
    reuse: &LockfileReuse,
    rows: &TargetRows<'_>,
) -> Result<Vec<Platform>, Vec<ResolveError>> {
    let resolver = PlatformResolver { ctx, reuse, rows };
    let declared_minecraft = requested
        .iter()
        .find(|platform| matches!(platform.value, Platform::Minecraft(_)));
    let minecraft = match declared_minecraft {
        Some(declared) => match resolver.lock(declared, held, None).await {
            Ok(pinned) => Some(pinned),
            Err(error) if reuse.resolves() => return Err(vec![error]),
            Err(_) => None,
        },
        None => None,
    };
    let held = match &minecraft {
        Some(pinned) if !held.contains(pinned) => &[],
        _ => held,
    };
    let minecraft_version = MinecraftPlatform::version_in(minecraft.as_slice());

    let tasks = requested.iter().map(|platform| {
        let (resolver, minecraft) = (&resolver, &minecraft);
        async move {
            match (&platform.value, minecraft) {
                (Platform::Minecraft(_), Some(pinned)) => Ok(pinned.clone()),
                _ => resolver.lock(platform, held, minecraft_version).await,
            }
        }
    });
    let locked: Vec<Result<Platform, ResolveError>> = join_at_most(CONCURRENCY, tasks).await;

    let mut platforms = Vec::with_capacity(locked.len());
    let mut errors = Vec::new();
    for platform in locked {
        match platform {
            Ok(platform) => platforms.push(platform),
            Err(error) => errors.push(error),
        }
    }

    match errors.is_empty() {
        true => Ok(platforms),
        false => Err(errors),
    }
}

struct PlatformResolver<'a> {
    ctx: &'a AppContext,
    reuse: &'a LockfileReuse,
    rows: &'a TargetRows<'a>,
}

impl PlatformResolver<'_> {
    async fn lock(
        &self,
        platform: &Spanned<Platform>,
        held: &[Platform],
        minecraft: Option<&str>,
    ) -> Result<Platform, ResolveError> {
        let held = held.iter().find(|pinned| pinned.satisfies(&platform.value));
        let resolve = async |_: &TaskHandle| -> Result<_, ProviderError> {
            let resolved = resolve_platform(&self.ctx.http, &platform.value, minecraft).await?;

            Ok((resolved, None))
        };

        self.reuse
            .reuse_or_resolve(
                self.rows,
                EntryKind::Platform.label(&platform.value),
                platform,
                held,
                resolve,
            )
            .await
    }
}

async fn resolve_platform(
    http: &ClientWithMiddleware,
    platform: &Platform,
    minecraft: Option<&str>,
) -> Result<Platform, ProviderError> {
    let required_minecraft = || minecraft.ok_or(ProviderError::PlatformRequired);

    Ok(match platform {
        Platform::Minecraft(requested) => Platform::Minecraft(MinecraftPlatform {
            version: Some(
                pin_version(requested.version.as_deref(), || {
                    latest_minecraft_release(http)
                })
                .await?,
            ),
        }),
        Platform::Fabric(requested) => Platform::Fabric(FabricPlatform {
            loader: Some(
                pin_version(requested.loader.as_deref(), || latest_fabric_loader(http)).await?,
            ),
        }),
        Platform::Quilt(requested) => Platform::Quilt(QuiltPlatform {
            loader: Some(
                pin_version(requested.loader.as_deref(), || latest_quilt_loader(http)).await?,
            ),
        }),
        Platform::NeoForge(requested) => Platform::NeoForge(NeoForgePlatform {
            loader: Some(
                pin_version(requested.loader.as_deref(), || async {
                    latest_neoforge(http, required_minecraft()?).await
                })
                .await?,
            ),
        }),
        Platform::Forge(requested) => Platform::Forge(ForgePlatform {
            loader: Some(
                pin_version(requested.loader.as_deref(), || async {
                    latest_forge(http, required_minecraft()?).await
                })
                .await?,
            ),
        }),
        // TODO: resolve `latest` in the build, api and proxy version fields once something reads them.
        Platform::Bukkit(_)
        | Platform::Spigot(_)
        | Platform::Paper(_)
        | Platform::Purpur(_)
        | Platform::Folia(_)
        | Platform::Sponge(_)
        | Platform::Velocity(_)
        | Platform::BungeeCord(_) => platform.clone(),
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
