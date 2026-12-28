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
        jobs::{Failures, Job, Jobs, Outcomes, Planned},
        reuse::Found,
        targets::Runner,
        LockfileReuse, ProviderError, ResolveError,
    },
};

use latest::{latest_fabric_loader, latest_minecraft_release, latest_quilt_loader};
pub(super) use latest::{latest_forge, latest_neoforge};

mod latest;

pub(super) struct DeclaredPlatforms<'a> {
    pub requested: &'a [Spanned<Platform>],
    pub held: &'a [Platform],
}

pub(super) struct Platforms {
    pub targets: Vec<LockedPlatforms>,
    pub reused: usize,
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

fn slot<'a>(
    jobs: &mut Jobs<PlatformKey<'a>>,
    reuse: &LockfileReuse,
    target: usize,
    key: PlatformKey<'a>,
    held: &[Platform],
) -> Planned<Platform> {
    let held = held
        .iter()
        .find(|pinned| pinned.satisfies(&key.declared.value));
    let reused = reuse.held(&key.declared.value, held);

    jobs.plan(target, key, reused)
}

pub(super) async fn resolve_platforms(
    runner: &Runner<'_>,
    declared: &[DeclaredPlatforms<'_>],
    failures: &mut Failures,
) -> Platforms {
    let reuse = runner.reuse;
    let lock = |job| lock_platform(runner, job);
    let name_of = |_: &PlatformKey| "platform".to_owned();
    let limit = Semaphore::new(CONCURRENCY);

    let mut minecraft_jobs = Jobs::new();
    let minecraft_slots: Vec<Option<Planned<Platform>>> = declared
        .iter()
        .enumerate()
        .map(|(target, declared)| declared.minecraft_slot(&mut minecraft_jobs, reuse, target))
        .collect();
    let results = minecraft_jobs.run(&limit, lock).await;
    let minecraft_locked = minecraft_jobs.record_failures(results, failures, name_of);

    let mut jobs = Jobs::new();
    let slots: Vec<Result<Vec<Planned<Platform>>, usize>> = declared
        .iter()
        .zip(minecraft_slots)
        .enumerate()
        .map(|(target, (declared, minecraft))| {
            let minecraft = match minecraft {
                Some(Planned::Locked(held)) => Some(held),
                Some(Planned::Job(job)) => match &minecraft_locked[job] {
                    Some(Ok(pinned)) => Some(pinned.clone()),
                    Some(Err(failure)) if reuse.resolves() => return Err(*failure),
                    _ => None,
                },
                None => None,
            };

            Ok(declared.slots(&mut jobs, reuse, target, minecraft.as_ref()))
        })
        .collect();
    let results = jobs.run(&limit, lock).await;
    let locked = jobs.record_failures(results, failures, name_of);
    let reused = minecraft_jobs.count_never_needed() + jobs.count_never_needed();
    let targets = slots
        .into_iter()
        .enumerate()
        .map(|(target, slots)| {
            let resolved = LockedPlatforms::of(slots, &locked);
            for failure in &resolved.failed {
                failures.hit(*failure, target);
            }

            resolved
        })
        .collect();

    Platforms { targets, reused }
}

async fn lock_platform(
    runner: &Runner<'_>,
    job: &Job<PlatformKey<'_>>,
) -> Result<Platform, ResolveError> {
    let platform = &job.key.declared.value;
    let task = runner.rows.row(platform.type_name(), &job.targets);
    let label = EntryKind::Platform.label(platform);
    let resolve = async |_: &TaskHandle| -> Result<_, ProviderError> {
        let minecraft = job.key.minecraft.as_deref();
        let resolved = resolve_platform(runner.app, platform, minecraft).await?;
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

    runner
        .reuse
        .resolve_new(task, label, job.key.declared.span, resolve)
        .await
}

impl<'a> DeclaredPlatforms<'a> {
    fn minecraft_slot(
        &self,
        jobs: &mut Jobs<PlatformKey<'a>>,
        reuse: &LockfileReuse,
        target: usize,
    ) -> Option<Planned<Platform>> {
        let minecraft = self
            .requested
            .iter()
            .find(|platform| platform.value.kind == PlatformKind::Minecraft)?;
        let key = PlatformKey {
            declared: minecraft,
            minecraft: None,
        };

        Some(slot(jobs, reuse, target, key, self.held))
    }

    fn slots(
        &self,
        jobs: &mut Jobs<PlatformKey<'a>>,
        reuse: &LockfileReuse,
        target: usize,
        minecraft: Option<&Platform>,
    ) -> Vec<Planned<Platform>> {
        let held = match minecraft {
            Some(pinned) if !self.held.contains(pinned) => &[],
            _ => self.held,
        };
        let version =
            Platform::minecraft_version(minecraft.map(std::slice::from_ref).unwrap_or_default());

        self.requested
            .iter()
            .map(|platform| {
                if let (PlatformKind::Minecraft, Some(pinned)) = (platform.value.kind, minecraft) {
                    Planned::Locked(pinned.clone())
                } else {
                    let key = PlatformKey {
                        declared: platform,
                        minecraft: version.map(str::to_owned),
                    };
                    slot(jobs, reuse, target, key, held)
                }
            })
            .collect()
    }
}

impl LockedPlatforms {
    fn of(slots: Result<Vec<Planned<Platform>>, usize>, locked: &Outcomes<Platform>) -> Self {
        let mut resolved = Self::default();
        match slots {
            Err(failure) => resolved.failed.push(failure),
            Ok(slots) => {
                for slot in slots {
                    match slot {
                        Planned::Locked(platform) => resolved.platforms.push(platform),
                        Planned::Job(job) => match &locked[job] {
                            Some(Ok(platform)) => resolved.platforms.push(platform.clone()),
                            Some(Err(failure)) => resolved.failed.push(*failure),
                            None => {}
                        },
                    }
                }
            }
        }

        resolved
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
