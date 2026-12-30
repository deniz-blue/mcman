use mcman_io::location::Location;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{Locked, LockedTarget, Lockfile},
    package::ResolvedPackage,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::Result;

use crate::{
    context::AppContext,
    resolve::{broken::BrokenEntries, mismatches::Mismatches, project::Project},
};

pub mod addon;
pub(crate) mod affected_targets;
mod artifacts;
mod batch;
pub mod broken;
pub mod concurrency;
mod curseforge_projects;
pub mod declared;
pub(crate) mod downloads;
mod error;
mod fetched_this_run;
pub(crate) mod file_name;
mod git;
pub mod include;
mod jobs;
pub(crate) mod local_sources;
mod mismatches;
mod modrinth_projects;
mod modrinth_versions;
mod package;
mod platform;
pub mod project;
mod reuse;
pub mod selection;
mod targets;
pub mod update;

pub use curseforge_projects::CurseForgeProjects;
pub use error::{ProviderError, ResolveError};
pub use fetched_this_run::FetchedThisRun;
pub(crate) use git::run_git;
pub use git::GitError;
pub(crate) use modrinth_projects::fetch_projects;
pub use modrinth_projects::ModrinthProjects;
pub(crate) use modrinth_versions::fetch_versions;
pub use modrinth_versions::ModrinthVersions;
pub use reuse::LockfileReuse;
pub(crate) use reuse::{has_entry_named, EntryName};
pub(crate) use targets::find_locked;
pub(crate) use targets::resolve_targets;

pub struct Resolution {
    pub targets: Vec<LockedTarget>,
    pub broken: BrokenEntries,
}

pub async fn resolve_all(
    ctx: &AppContext,
    project: &Project,
    held: &Lockfile,
    reuse: &LockfileReuse,
    parent: &TaskHandle,
) -> Result<Resolution> {
    let flat = &project.flat;
    reuse.check_names(flat)?;
    ctx.modrinth_projects
        .include_in_next_fetch(modrinth_projects::ids_in_manifest(flat))
        .await;
    ctx.modrinth_versions
        .include_in_next_fetch(modrinth_versions::ids_in_manifest(flat))
        .await;

    let location = Location::Path(project.manifest_path.clone());
    let targets: Vec<_> = flat
        .targets
        .iter()
        .map(|target| (target, held.target(&target.target.name)))
        .collect();
    let resolutions = resolve_targets(ctx, &location, &targets, reuse, parent).await;
    report_reused_entries(parent, resolutions.reused_entries);

    let mut broken = BrokenEntries::default();
    let mut mismatches = Mismatches::default();
    let mut locked = Vec::with_capacity(targets.len());
    for ((target, held), resolved) in targets.iter().zip(resolutions.targets) {
        if !reuse.resolves() {
            let name = &target.target.name;
            mismatches.compare_target(name, *held, resolved.lock.as_ref(), &resolved.failed);
        }
        locked.extend(resolved.lock);
    }
    for failure in resolutions.failures {
        let names = failure.targets.iter().map(|&at| {
            let name = &targets[at].0.target.name;
            name.clone()
        });
        if reuse.resolves() {
            broken.merge(failure.name, names.collect(), failure.error.into());
        } else {
            let is_locked = failure.targets.iter().any(|&at| targets[at].1.is_some());
            mismatches.declare(failure.error, is_locked);
        }
    }

    if !reuse.resolves() {
        mismatches.compare_target_names(&held.targets, &locked);
        mismatches.into_result()?;
    }

    Ok(Resolution {
        targets: locked,
        broken,
    })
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
    pub version_number: Option<String>,
}

impl<A> Resolved<A> {
    pub fn new(resolved: A, package: ResolvedPackage) -> Self {
        Self {
            resolved,
            packages: vec![package],
            version_number: None,
        }
    }

    fn download_size(&self) -> Option<Amount> {
        let downloads = self.packages.iter().flat_map(ResolvedPackage::downloads);
        let total: u64 = downloads.filter_map(|download| download.size).sum();

        (total > 0).then_some(Amount::Bytes(total))
    }

    fn locked_in(self, directory: &RelativePath) -> Locked<A> {
        Locked {
            resolved: self.resolved,
            directory: directory.clone(),
            packages: self.packages,
        }
    }
}
