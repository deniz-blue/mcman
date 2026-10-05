use std::path::Path;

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
mod target;

pub use error::{ProviderError, ResolveError};
pub use git::GitError;
pub use package::resolve_package;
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

    let location = Location::Path(manifest.to_owned());
    let mut targets = Vec::new();

    for target in &flat.targets {
        let name = target.target.name.as_str();
        let locked = held
            .targets
            .iter()
            .find(|locked| locked.name == name)
            .filter(|_| *reuse != LockfileReuse::Never);

        targets.push(resolve_target(ctx, &location, target, locked, reuse, parent).await?);
    }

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
