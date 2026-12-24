use std::path::Path;

use mcman_io::location::Location;
use mcman_model::{
    flat::FlatManifest,
    lockfile::{LockedTarget, Lockfile},
    package::ResolvedPackage,
};
use mcman_output::{Outcome, TaskHandle};
use miette::Result;

use crate::{broken::BrokenEntries, context::AppContext, resolve::mismatches::Mismatches};

pub mod addon;
mod artifacts;
mod curseforge_projects;
mod error;
mod fetched_this_run;
mod git;
pub mod include;
mod mismatches;
mod modrinth_projects;
mod package;
mod platform;
mod reuse;
mod target;

pub(crate) use curseforge_projects::mod_with_slug;
pub use curseforge_projects::CurseForgeProjects;
pub use error::{ProviderError, ResolveError};
pub use fetched_this_run::FetchedThisRun;
pub(crate) use git::run_git;
pub use git::GitError;
pub use modrinth_projects::ModrinthProjects;
pub(crate) use modrinth_projects::{fetch_projects, IDS_PER_REQUEST};
pub use reuse::LockfileReuse;
pub(crate) use reuse::{has_entry_named, EntryName};
pub(crate) use target::find_locked;
pub use target::resolve_target;

pub struct Resolution {
    pub targets: Vec<LockedTarget>,
    pub broken: BrokenEntries,
}

pub async fn resolve_all(
    ctx: &AppContext,
    manifest: &Path,
    flat: &FlatManifest,
    held: &Lockfile,
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Result<Resolution> {
    reuse.check_names(flat)?;
    ctx.modrinth_projects
        .include_in_next_fetch(modrinth_projects::declared_in(flat))
        .await;

    let location = Location::Path(manifest.to_owned());
    let this_run = FetchedThisRun::default();
    let mut targets = Vec::with_capacity(flat.targets.len());
    let mut broken = BrokenEntries::default();
    let mut mismatches = Mismatches::default();
    let mut reused_entries = 0;
    for target in &flat.targets {
        let name = &target.target.name;
        let locked = held.target(name);
        let resolved =
            resolve_target(ctx, &location, target, locked, reuse, &this_run, parent).await;
        reused_entries += resolved.reused_entries;
        if reuse.resolves() {
            for failed in resolved.errors {
                broken.add(failed.name, name, failed.error.into());
            }
        } else {
            mismatches.compare_target(name, locked, resolved.lock.as_ref(), resolved.errors);
        }
        targets.extend(resolved.lock);
    }
    report_reused_entries(parent, reused_entries);

    if !reuse.resolves() {
        mismatches.compare_target_names(&held.targets, &targets);
        mismatches.into_result()?;
    }

    Ok(Resolution { targets, broken })
}

fn report_reused_entries(parent: &TaskHandle, count: usize) {
    let entries = match count {
        0 => return,
        1 => "1 locked entry".to_owned(),
        count => format!("{count} locked entries"),
    };
    parent.task(entries).finish(Outcome::Skipped, None);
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
