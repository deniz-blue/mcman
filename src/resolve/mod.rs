use std::path::Path;

use futures::{stream, StreamExt, TryStreamExt};
use miette::{bail, Result};

use crate::{
    context::AppContext,
    core::location::Location,
    flat::FlatManifest,
    lockfile::{LockedTarget, Lockfile},
    output::TaskHandle,
    package::Package,
};

pub mod addon;
mod error;
mod git;
pub mod include;
mod package;
mod pin;
mod platform;
mod reuse;
mod satisfies;
mod target;

pub use error::{ProviderError, ResolveError};
pub use reuse::LockfileReuse;
pub use satisfies::Satisfies;
pub use target::resolve_target;

pub const LATEST: &str = "latest";

pub async fn resolve_all(
    ctx: &AppContext,
    manifest: &Path,
    flat: &FlatManifest,
    held: &Lockfile,
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Result<Vec<LockedTarget>> {
    reuse.check_names(flat)?;

    let location = Location::Path(manifest.to_owned());
    let targets: Vec<LockedTarget> = stream::iter(&flat.targets)
        .then(|target| {
            let locked = held.target(&target.target.name);
            resolve_target(ctx, &location, target, locked, reuse, parent)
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
    pub packages: Vec<Package>,
}

impl<A> Resolved<A> {
    pub fn new(resolved: A, package: Package) -> Self {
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
