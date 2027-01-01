use std::collections::HashSet;

use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    flat::FlatTarget, manifest::TargetMeta, platform::Platform, target::ResolvedTarget,
};
use mcman_output::TaskReporter;
use miette::Result;

use crate::project::{
    builder::TargetBuilder,
    target_files::{self, needed_packages, TargetFolder},
};
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    broken::BrokenEntries,
    context::AppContext,
    package_cache::{object_file::ObjectFile, CachedPackages, TargetPackages},
    project::Project,
    reuse::LockfileReuse,
    selection::{declared_target, TargetSelection},
    update::{locked_target, resolve_lockfile, update_lockfile, LockUpdate},
};

#[derive(Clone, Copy)]
pub struct SelectedTarget<'f, 'l> {
    pub declared: &'f FlatTarget,
    pub locked: &'l ResolvedTarget,
}

pub struct BuiltTarget {
    pub name: String,
    pub files: Vec<ObjectFile>,
    pub overwritten: HashSet<RelativePath>,
    pub left_to_players: HashSet<RelativePath>,
    pub meta: TargetMeta,
    pub platforms: Vec<Platform>,
}

pub async fn build(
    ctx: &AppContext,
    project: &Project,
    selection: &TargetSelection,
    reuse: &LockfileReuse,
    reporter: &TaskReporter,
) -> Result<Vec<BuiltTarget>> {
    let selected = selection.select(&project.flat)?;
    let LockUpdate {
        targets: locked,
        mut broken,
        ..
    } = update_lockfile(ctx, project, reuse, reporter).await?;

    for entry in broken.take_unasked(selection) {
        reporter.warn(entry.warning(project.flat.targets.len()));
    }

    let resolved = selected
        .iter()
        .copied()
        .filter(|flat| !broken.includes_target(&flat.target.name))
        .collect();
    let targets = locked_targets(&locked, resolved)?;
    let cached = cache_needed(ctx, project, &targets, reporter, &mut broken).await;
    let targets: Vec<SelectedTarget<'_, '_>> = targets
        .into_iter()
        .filter(|target| !broken.includes_target(&target.declared.target.name))
        .collect();
    let mut builder = TargetBuilder::start(ctx, project, reporter).await?;
    let exported = builder.export(&targets, &cached, &mut broken).await;
    if let TargetSelection::All = selection {
        builder.uninstall_undeclared_targets(&mut broken).await?;
    }
    let built = builder.install(exported, &mut broken).await?;

    let not_built: Vec<&str> = selected
        .iter()
        .map(|flat| flat.target.name.as_str())
        .filter(|name| broken.includes_target(name))
        .collect();
    if !not_built.is_empty() {
        reporter.warn(format!("not built: {}", quoted(&not_built)));
    }

    broken.into_all_errors()?;

    Ok(built)
}

pub(crate) async fn exported_files(
    ctx: &AppContext,
    project: &Project,
    target: &str,
    reporter: &TaskReporter,
) -> Result<Vec<ObjectFile>> {
    let declared = declared_target(&project.flat, target)?;
    let selection = TargetSelection::Named(vec![target.to_owned()]);
    let LockUpdate {
        targets,
        mut broken,
        ..
    } = resolve_lockfile(ctx, project, reporter).await?;
    broken.take_unasked(&selection);
    broken.into_all_errors()?;

    let locked = locked_target(&targets, target)?;
    let kind = declared.target.kind;
    let listed = [(target, needed_packages(kind, locked))];
    let packages = TargetPackages {
        manifest: Location::Path(project.manifest_path.clone()),
        targets: &listed,
        target_count: project.flat.targets.len(),
    };
    let mut uncached = BrokenEntries::default();
    let cached = packages.cache(ctx, |_| true, reporter, &mut uncached).await;
    uncached.into_all_errors()?;

    let files = TargetFile::of_target(kind, locked, &cached)?;
    let task = reporter.task("Exporting");
    let into = TargetFolder {
        path: project.directory(),
        built_before: None,
        after_warnings: "",
    };
    let selected = SelectedTarget { declared, locked };
    let exported = target_files::export(ctx, selected, &files, &into, &task).await?;

    Ok(exported.files)
}

async fn cache_needed(
    ctx: &AppContext,
    project: &Project,
    targets: &[SelectedTarget<'_, '_>],
    reporter: &TaskReporter,
    broken: &mut BrokenEntries,
) -> CachedPackages {
    let needed: Vec<_> = targets
        .iter()
        .map(|SelectedTarget { declared, locked }| {
            let needed = needed_packages(declared.target.kind, locked);

            (declared.target.name.as_str(), needed)
        })
        .collect();
    let packages = TargetPackages {
        manifest: Location::Path(project.manifest_path.clone()),
        targets: &needed,
        target_count: project.flat.targets.len(),
    };

    packages.cache(ctx, |_| true, reporter, broken).await
}

fn locked_targets<'f, 'l>(
    targets: &'l [ResolvedTarget],
    selected: Vec<&'f FlatTarget>,
) -> Result<Vec<SelectedTarget<'f, 'l>>> {
    selected
        .into_iter()
        .map(|declared| {
            let locked = locked_target(targets, &declared.target.name)?;

            Ok(SelectedTarget { declared, locked })
        })
        .collect()
}

fn quoted(targets: &[&str]) -> String {
    let names: Vec<String> = targets.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}
