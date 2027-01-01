use std::future::Future;

use mcman_kdl::Spanned;
use mcman_model::{
    flat::FlatTarget,
    manifest::EntryNodeKind,
    platform::{Platform, PlatformKind},
    version::LATEST,
};
use mcman_output::TaskHandle;
use tokio::sync::Semaphore;

use crate::{
    context::{AppContext, CONCURRENCY},
    error::{ProviderError, ResolveError},
    jobs::{EntryResults, Failures, LockedOrPending, SharedEntries, SharedEntry},
    locking::LockedLines,
    reuse::{LockfileReuse, NewlyResolved},
    targets::ResolveRun,
};

use crate::platform::latest::latest_forge;
use crate::platform::latest::latest_neoforge;
use latest::{latest_fabric_loader, latest_minecraft_release, latest_quilt_loader};

pub(super) mod latest;

pub(super) struct DeclaredPlatforms<'a> {
    requested: &'a [Spanned<Platform>],
    held: LockedLines<'a>,
}

pub(super) struct Platforms {
    pub targets: Vec<LockedPlatforms>,
    pub reused: usize,
}

#[derive(Default)]
pub struct LockedPlatforms {
    pub platforms: Vec<Platform>,
    pub failed: bool,
    failures: Vec<usize>,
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
    shared_entries: &mut SharedEntries<PlatformKey<'a>>,
    reuse: &LockfileReuse,
    target: usize,
    key: PlatformKey<'a>,
    held: LockedLines<'_>,
) -> LockedOrPending<Platform> {
    let written = &key.declared.value;
    if !written.needs_lookup() {
        return LockedOrPending::Locked(written.clone());
    }
    let minecraft = key.minecraft.as_ref().map(|version| Platform {
        version: Some(version.clone()),
        ..Platform::unpinned(PlatformKind::Minecraft)
    });
    let held = held.platform(written, minecraft.as_slice());
    let reused = reuse.held(written, held.as_ref());

    shared_entries.add_unless_locked(target, key, reused)
}

pub(super) async fn resolve_platforms(
    resolve_run: &ResolveRun<'_>,
    declared: &[DeclaredPlatforms<'_>],
    failures: &mut Failures,
) -> Platforms {
    let reuse = resolve_run.reuse;
    let lock = |shared_entry| lock_platform(resolve_run, shared_entry);
    let name_of = |_: &PlatformKey| "platform".to_owned();
    let limit = Semaphore::new(CONCURRENCY);

    let mut minecraft_entries = SharedEntries::new();
    let minecraft_slots: Vec<Option<LockedOrPending<Platform>>> = declared
        .iter()
        .enumerate()
        .map(|(target, declared)| declared.minecraft_slot(&mut minecraft_entries, reuse, target))
        .collect();
    let results = minecraft_entries.run(&limit, lock).await;
    let minecraft_locked = minecraft_entries.record_failures(results, failures, name_of);

    let mut shared_entries = SharedEntries::new();
    let slots: Vec<Result<Vec<LockedOrPending<Platform>>, usize>> = declared
        .iter()
        .zip(minecraft_slots)
        .enumerate()
        .map(|(target, (declared, minecraft))| {
            let minecraft = match minecraft {
                Some(LockedOrPending::Locked(held)) => Some(held),
                Some(LockedOrPending::Pending(shared_entry)) => {
                    match &minecraft_locked[shared_entry] {
                        Some(Ok(pinned)) => Some(pinned.clone()),
                        Some(Err(failure)) if reuse.resolves() => return Err(*failure),
                        _ => None,
                    }
                }
                None => None,
            };

            Ok(declared.slots(&mut shared_entries, reuse, target, minecraft.as_ref()))
        })
        .collect();
    let results = shared_entries.run(&limit, lock).await;
    let locked = shared_entries.record_failures(results, failures, name_of);
    let reused = minecraft_entries.count_never_needed() + shared_entries.count_never_needed();
    let targets = slots
        .into_iter()
        .enumerate()
        .map(|(target, slots)| {
            let resolved = LockedPlatforms::of(slots, &locked);
            for failure in &resolved.failures {
                failures.hit(*failure, target);
            }

            resolved
        })
        .collect();

    Platforms { targets, reused }
}

async fn lock_platform(
    resolve_run: &ResolveRun<'_>,
    shared_entry: &SharedEntry<PlatformKey<'_>>,
) -> Result<Platform, ResolveError> {
    let platform = &shared_entry.key.declared.value;
    let task = resolve_run
        .entry_tasks
        .task_for(platform.type_name(), &shared_entry.targets);
    let label = EntryNodeKind::Platform.label(platform);
    let resolve = async |_: &TaskHandle| -> Result<_, ProviderError> {
        let minecraft = shared_entry.key.minecraft.as_deref();
        let resolved = resolve_platform(resolve_run.app, platform, minecraft).await?;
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

    resolve_run
        .reuse
        .resolve_new(task, label, shared_entry.key.declared.span, resolve)
        .await
}

impl<'a> DeclaredPlatforms<'a> {
    pub fn new(target: &'a FlatTarget, held: LockedLines<'a>) -> Self {
        Self {
            requested: &target.scope.platforms,
            held,
        }
    }

    fn minecraft_slot(
        &self,
        shared_entries: &mut SharedEntries<PlatformKey<'a>>,
        reuse: &LockfileReuse,
        target: usize,
    ) -> Option<LockedOrPending<Platform>> {
        let minecraft = self
            .requested
            .iter()
            .find(|platform| platform.value.kind == PlatformKind::Minecraft)?;
        let key = PlatformKey {
            declared: minecraft,
            minecraft: None,
        };

        Some(slot(shared_entries, reuse, target, key, self.held))
    }

    fn slots(
        &self,
        shared_entries: &mut SharedEntries<PlatformKey<'a>>,
        reuse: &LockfileReuse,
        target: usize,
        minecraft: Option<&Platform>,
    ) -> Vec<LockedOrPending<Platform>> {
        let version =
            Platform::minecraft_version(minecraft.map(std::slice::from_ref).unwrap_or_default());

        self.requested
            .iter()
            .map(|platform| {
                if let (PlatformKind::Minecraft, Some(pinned)) = (platform.value.kind, minecraft) {
                    LockedOrPending::Locked(pinned.clone())
                } else {
                    let key = PlatformKey {
                        declared: platform,
                        minecraft: version.map(str::to_owned),
                    };
                    slot(shared_entries, reuse, target, key, self.held)
                }
            })
            .collect()
    }
}

impl LockedPlatforms {
    fn of(
        slots: Result<Vec<LockedOrPending<Platform>>, usize>,
        locked: &EntryResults<Platform>,
    ) -> Self {
        let mut resolved = Self::default();
        match slots {
            Err(failure) => resolved.failures.push(failure),
            Ok(slots) => {
                for slot in slots {
                    match slot {
                        LockedOrPending::Locked(platform) => resolved.platforms.push(platform),
                        LockedOrPending::Pending(shared_entry) => match &locked[shared_entry] {
                            Some(Ok(platform)) => resolved.platforms.push(platform.clone()),
                            Some(Err(failure)) => resolved.failures.push(*failure),
                            None => {}
                        },
                    }
                }
            }
        }
        resolved.failed = !resolved.failures.is_empty();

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
