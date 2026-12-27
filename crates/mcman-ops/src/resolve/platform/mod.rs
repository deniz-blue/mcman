use std::future::Future;

use mcman_kdl::Spanned;
use mcman_model::{
    manifest::EntryKind,
    platform::{Platform, PlatformKind},
    satisfies::{Satisfies, LATEST},
};
use mcman_output::TaskHandle;
use tokio::sync::Semaphore;

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{
        jobs::{Failures, Job, Jobs, Rows},
        reuse::Found,
        LockfileReuse, ProviderError,
    },
};

use latest::{latest_fabric_loader, latest_minecraft_release, latest_quilt_loader};
pub(super) use latest::{latest_forge, latest_neoforge};

mod latest;

pub(super) struct DeclaredPlatforms<'a> {
    pub requested: &'a [Spanned<Platform>],
    pub held: &'a [Platform],
}

#[derive(Default)]
pub(super) struct LockedPlatforms {
    pub platforms: Vec<Platform>,
    pub failed: Vec<usize>,
}

struct PlatformKey<'a> {
    declared: &'a Spanned<Platform>,
    minecraft: Option<String>,
}

impl PartialEq for PlatformKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.declared.value == other.declared.value && self.minecraft == other.minecraft
    }
}

enum Slot {
    Held(Platform),
    Job(usize),
}

fn slot<'a>(
    jobs: &mut Jobs<PlatformKey<'a>>,
    reuse: &LockfileReuse,
    target: usize,
    key: PlatformKey<'a>,
    held: &[Platform],
) -> Slot {
    let held = held
        .iter()
        .find(|pinned| pinned.satisfies(&key.declared.value));

    match reuse.held(&key.declared.value, held) {
        Some(held) => {
            jobs.locked_for(target, key);
            Slot::Held(held)
        }
        None => Slot::Job(jobs.needed_by(target, key)),
    }
}

pub(super) async fn resolve_platforms(
    ctx: &AppContext,
    declared: &[DeclaredPlatforms<'_>],
    reuse: &LockfileReuse,
    rows: &Rows<'_>,
    failures: &mut Failures,
    reused: &mut usize,
) -> Vec<LockedPlatforms> {
    let lock = async |job: &Job<PlatformKey<'_>>| {
        let platform = &job.key.declared.value;
        let task = rows.row(platform.type_name(), &job.targets);
        let label = EntryKind::Platform.label(platform);
        let resolve = async |_: &TaskHandle| -> Result<_, ProviderError> {
            let minecraft = job.key.minecraft.as_deref();
            let resolved = resolve_platform(ctx, platform, minecraft).await?;
            let row = match resolved.pinned_version() {
                Some(version) => format!("{} {version}", resolved.type_name()),
                None => resolved.type_name().to_owned(),
            };

            Ok(Found {
                resolved,
                row,
                size: None,
            })
        };

        reuse
            .resolve_new(task, label, job.key.declared.span, resolve)
            .await
    };
    let name_of = |_: &PlatformKey| "platform".to_owned();

    let mut minecraft_jobs = Jobs::new();
    let minecraft_slots: Vec<Option<Slot>> = declared
        .iter()
        .enumerate()
        .map(|(target, declared)| {
            let minecraft = declared
                .requested
                .iter()
                .find(|platform| platform.value.kind == PlatformKind::Minecraft)?;
            let key = PlatformKey {
                declared: minecraft,
                minecraft: None,
            };

            Some(slot(&mut minecraft_jobs, reuse, target, key, declared.held))
        })
        .collect();
    let limit = Semaphore::new(CONCURRENCY);
    let results = minecraft_jobs.run(&limit, lock).await;
    let minecraft_locked = minecraft_jobs.record_failures(results, failures, name_of);

    let mut jobs = Jobs::new();
    let slots: Vec<Result<Vec<Slot>, usize>> = declared
        .iter()
        .zip(minecraft_slots)
        .enumerate()
        .map(|(target, (declared, minecraft))| {
            let minecraft = match minecraft {
                Some(Slot::Held(held)) => Some(held),
                Some(Slot::Job(job)) => match &minecraft_locked[job] {
                    Some(Ok(pinned)) => Some(pinned.clone()),
                    Some(Err(failure)) if reuse.resolves() => return Err(*failure),
                    _ => None,
                },
                None => None,
            };
            let held = match &minecraft {
                Some(pinned) if !declared.held.contains(pinned) => &[],
                _ => declared.held,
            };
            let version = Platform::minecraft_version(minecraft.as_slice());

            Ok(declared
                .requested
                .iter()
                .map(|platform| match (platform.value.kind, &minecraft) {
                    (PlatformKind::Minecraft, Some(pinned)) => Slot::Held(pinned.clone()),
                    _ => {
                        let key = PlatformKey {
                            declared: platform,
                            minecraft: version.map(str::to_owned),
                        };
                        slot(&mut jobs, reuse, target, key, held)
                    }
                })
                .collect())
        })
        .collect();
    let results = jobs.run(&limit, lock).await;
    let locked = jobs.record_failures(results, failures, name_of);
    *reused += minecraft_jobs.count_never_needed() + jobs.count_never_needed();

    slots
        .into_iter()
        .enumerate()
        .map(|(target, slots)| {
            let mut resolved = LockedPlatforms::default();
            match slots {
                Err(failure) => resolved.failed.push(failure),
                Ok(slots) => {
                    for slot in slots {
                        match slot {
                            Slot::Held(platform) => resolved.platforms.push(platform),
                            Slot::Job(job) => match &locked[job] {
                                Some(Ok(platform)) => resolved.platforms.push(platform.clone()),
                                Some(Err(failure)) => resolved.failed.push(*failure),
                                None => {}
                            },
                        }
                    }
                }
            }
            for failure in &resolved.failed {
                failures.hit(*failure, target);
            }

            resolved
        })
        .collect()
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
