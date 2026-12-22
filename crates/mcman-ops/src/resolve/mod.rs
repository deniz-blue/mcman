use std::path::Path;

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::location::Location;
use mcman_model::{
    flat::FlatManifest,
    lockfile::{LockedTarget, Lockfile},
    package::ResolvedPackage,
};
use mcman_output::TaskHandle;
use miette::{bail, Result};

use crate::context::AppContext;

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
    parent: &TaskHandle,
) -> Result<Vec<LockedTarget>> {
    reuse.check_names(flat)?;
    ctx.modrinth_projects
        .include_in_next_fetch(modrinth_projects::declared_in(flat))
        .await;

    let location = Location::Path(manifest.to_owned());
    let this_run = FetchedThisRun::default();
    let targets: Vec<LockedTarget> = stream::iter(&flat.targets)
        .then(|target| {
            let locked = held.target(&target.target.name);
            resolve_target(ctx, &location, target, locked, reuse, &this_run, parent)
        })
        .try_collect()
        .await?;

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
