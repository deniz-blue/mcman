use std::path::Path;

use mcman_io::location::Location;
use mcman_model::{
    flat::FlatManifest,
    lockfile::{LockedTarget, Lockfile},
    package::ResolvedPackage,
};
use mcman_output::TaskHandle;
use miette::{bail, Report, Result};

use crate::{context::AppContext, project::TargetSelection, with_causes};

pub mod addon;
mod artifacts;
mod error;
mod fetched_this_run;
mod git;
pub mod include;
mod modrinth_projects;
mod package;
mod platform;
mod reuse;
mod target;

pub use error::{ProviderError, ResolveError};
pub use fetched_this_run::FetchedThisRun;
pub use modrinth_projects::ModrinthProjects;
pub(crate) use modrinth_projects::{fetch_projects, IDS_PER_REQUEST};
pub(crate) use reuse::has_entry_named;
pub use reuse::LockfileReuse;
pub use target::resolve_target;

pub async fn resolve_all(
    ctx: &AppContext,
    manifest: &Path,
    flat: &FlatManifest,
    held: &Lockfile,
    reuse: &LockfileReuse,
    asked_for: &TargetSelection,
    parent: &TaskHandle,
) -> Result<Vec<LockedTarget>> {
    reuse.check_names(flat)?;
    ctx.modrinth_projects
        .include_in_next_fetch(modrinth_projects::declared_in(flat))
        .await;

    let location = Location::Path(manifest.to_owned());
    let this_run = FetchedThisRun::default();
    let mut targets = Vec::with_capacity(flat.targets.len());
    for target in &flat.targets {
        let name = &target.target.name;
        let locked = held.target(name);
        match resolve_target(ctx, &location, target, locked, reuse, &this_run, parent).await {
            Ok(resolved) => targets.push(resolved),
            Err(error) if *reuse == LockfileReuse::Only || asked_for.includes(name) => {
                return Err(error.into());
            }
            Err(error) => {
                parent.warn(format!(
                    "`{name}` is left as it was in mcman.lock: {}",
                    with_causes(&Report::from(error))
                ));
                targets.extend(locked.cloned());
            }
        }
    }

    if *reuse == LockfileReuse::Only && targets != held.targets {
        bail!("the lockfile does not match the manifest, and `--locked` was given");
    }

    Ok(targets)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved<A> {
    pub resolved: A,
    pub packages: Vec<ResolvedPackage>,
}

impl<A> Resolved<A> {
    pub fn new(resolved: A, package: ResolvedPackage) -> Self {
        Self {
            resolved,
            packages: vec![package],
        }
    }

    pub fn map<B>(self, f: impl FnOnce(A) -> B) -> Resolved<B> {
        Resolved {
            resolved: f(self.resolved),
            packages: self.packages,
        }
    }
}
