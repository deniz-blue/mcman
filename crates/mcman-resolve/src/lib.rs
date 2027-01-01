use mcman_io::location::Location;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    lockfile::{Locked, LockedTarget, Lockfile},
    package::ResolvedPackage,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::Result;

use crate::reuse::LockfileReuse;
use crate::targets::resolve_targets;
use crate::{broken::BrokenEntries, context::AppContext, mismatches::Mismatches, project::Project};

pub mod addon;
pub mod affected_targets;
mod artifacts;
mod batch;
pub mod broken;
pub mod concurrency;
pub mod context;
pub mod curseforge_projects;
pub mod declared;
pub mod downloads;
pub mod error;
pub mod fetched_this_run;
pub mod file_name;
pub mod git;
pub mod identified;
pub mod include;
mod jobs;
pub mod local_sources;
pub mod locking;
mod mismatches;
pub mod modrinth_projects;
pub mod modrinth_updates;
pub mod modrinth_versions;
mod package;
pub mod package_cache;
mod platform;
pub mod project;
pub mod reuse;
pub mod selection;
pub(crate) mod targets;
pub mod update;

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
    let targets: Vec<_> = flat.targets.iter().collect();
    let resolutions = resolve_targets(ctx, &location, &targets, held, reuse, parent).await;
    report_reused_entries(parent, resolutions.reused_entries);

    let mut broken = BrokenEntries::default();
    let mut mismatches = Mismatches::default();
    for failure in resolutions.failures {
        if reuse.resolves() {
            let names = failure.targets.iter().map(|&at| {
                let name = &targets[at].target.name;
                name.clone()
            });
            broken.merge(failure.name, names.collect(), failure.error.into());
        } else {
            mismatches.declare(failure.error);
        }
    }
    mismatches.into_result()?;

    Ok(Resolution {
        targets: resolutions.targets.into_iter().flatten().collect(),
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

    fn locked_in(self, line: String, directory: &RelativePath) -> Locked<A> {
        Locked {
            line,
            resolved: self.resolved,
            directory: directory.clone(),
            packages: self.packages,
        }
    }
}
