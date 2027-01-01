use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use futures::{stream, StreamExt};
use mcman_io::{fs::remove_directory_if_empty, relative_path::RelativePath};
use mcman_model::{manifest::TargetMeta, platform::Platform};
use mcman_output::{Amount, TaskHandle, TaskReporter};
use miette::Result;

use crate::{
    install::{
        self,
        blacklist::Blacklist,
        installed::{load_installed, write_installed, InstalledTarget, InstalledTargets},
        seen_files::SeenFiles,
        LocalFolder, Replaceable,
    },
    project::{
        target_files::{self, overwritten_paths, paths_left_to_players, TargetFolder},
        targets::{BuiltTarget, SelectedTarget},
    },
};
use mcman_check::target_file::TargetFile;
use mcman_resolve::{
    affected_targets::after_a_warning,
    broken::BrokenEntries,
    context::AppContext,
    package_cache::{object_file::ObjectFile, CachedPackages},
    project::Project,
};

pub struct TargetBuilder<'a> {
    ctx: &'a AppContext,
    project: &'a Project,
    installed: InstalledTargets,
    blacklist: Blacklist,
    task: TaskHandle,
    seen: SeenFiles,
}

struct ExportedTarget {
    installed: InstalledTarget,
    meta: TargetMeta,
    platforms: Vec<Platform>,
    overwritten: HashSet<RelativePath>,
    left_to_players: HashSet<RelativePath>,
    label: String,
    written_path: String,
    task: TaskHandle,
}

pub struct Exported(Vec<ExportedTarget>);

impl<'a> TargetBuilder<'a> {
    pub async fn start(
        ctx: &'a AppContext,
        project: &'a Project,
        reporter: &TaskReporter,
    ) -> Result<Self> {
        let installed = load_installed(&project.manifest_path).await?;
        let task = reporter.task("Building");
        let record = ctx.store.seen_files_path(&project.manifest_path);

        Ok(Self {
            seen: SeenFiles::load(&record).await,
            ctx,
            project,
            installed,
            blacklist: Blacklist::new(project.directory(), &project.manifest_path).await?,
            task,
        })
    }

    pub async fn export(
        &self,
        targets: &[SelectedTarget<'_, '_>],
        cached: &CachedPackages,
        broken: &mut BrokenEntries,
    ) -> Exported {
        let target_count = self.project.flat.targets.len();
        let exported: Vec<(&str, Result<_>)> = stream::iter(targets)
            .then(|&target| async move {
                let SelectedTarget {
                    declared: flat,
                    locked,
                } = target;
                let export = async {
                    let task = self.task.task(locked.name.clone());
                    let kind = flat.target.kind;
                    let files = TargetFile::of_target(kind, locked, cached)?;
                    let written = flat.target.path.as_deref().unwrap_or(Path::new("./"));
                    let root = path_clean::clean(written);
                    let folder = self.project.directory().join(&root);
                    let after_warnings = after_a_warning(&[&locked.name], target_count);
                    let into = TargetFolder {
                        path: &folder,
                        built_before: self.installed.get(&locked.name),
                        after_warnings: &after_warnings,
                    };
                    let exported =
                        target_files::export(self.ctx, target, &files, &into, &task).await?;
                    let label = match exported.unsup_version {
                        Some(version) => format!("{} version {version}", locked.name),
                        None => locked.name.clone(),
                    };

                    Ok(ExportedTarget {
                        installed: InstalledTarget {
                            name: locked.name.clone(),
                            files: exported.files,
                            root,
                            files_before_first_build: Vec::new(),
                            left_out_for_own_mods: Vec::new(),
                        },
                        meta: flat.scope.meta.clone(),
                        platforms: locked.platforms.clone(),
                        overwritten: overwritten_paths(kind, &files),
                        left_to_players: paths_left_to_players(kind, &files),
                        label,
                        written_path: written.display().to_string(),
                        task,
                    })
                };

                (locked.name.as_str(), export.await)
            })
            .collect()
            .await;

        Exported(
            exported
                .into_iter()
                .filter_map(|(name, export)| {
                    export
                        .map_err(|error| broken.push_broken_target(name, "export", error))
                        .ok()
                })
                .collect(),
        )
    }

    pub async fn install(
        mut self,
        exported: Exported,
        broken: &mut BrokenEntries,
    ) -> Result<Vec<BuiltTarget>> {
        let mut built = Vec::new();
        for ExportedTarget {
            installed,
            meta,
            platforms,
            overwritten,
            left_to_players,
            label,
            written_path,
            task,
        } in exported.0
        {
            match self.place_files(&installed, &overwritten).await {
                Ok(()) => {
                    let size = installed.files.iter().map(|file| file.object.size).sum();
                    built.push(BuiltTarget {
                        name: installed.name.clone(),
                        files: installed.files.clone(),
                        overwritten,
                        left_to_players,
                        meta,
                        platforms,
                    });
                    self.record(installed).await?;
                    task.finish_target(label, Amount::Bytes(size), written_path);
                }
                Err(error) => broken.push_broken_target(&installed.name, "install", error),
            }
        }

        let record = self.ctx.store.seen_files_path(&self.project.manifest_path);
        self.seen.save(&record).await;

        Ok(built)
    }

    async fn place_files(
        &self,
        target: &InstalledTarget,
        overwritten: &HashSet<RelativePath>,
    ) -> Result<()> {
        let previous = self.installed.get(&target.name);
        self.blacklist.check(target).await?;
        if let Some(previous) = previous {
            self.blacklist.check(previous).await?;
        }

        let recorded: &[ObjectFile] = match previous {
            Some(previous) if previous.root != target.root => {
                self.uninstall(previous).await?;
                &[]
            }
            Some(previous) => {
                let root = self.root_path(&previous.root);
                let stale = previous.files_not_in(target);
                install::remove_files(&previous.name, &root, &stale, &self.task).await?;
                &previous.files
            }
            None => &[],
        };

        let root = self.root_path(&target.root);
        let folder = LocalFolder {
            root: &root,
            seen: &self.seen,
        };
        let replaceable = Replaceable {
            recorded,
            overwritten,
        };
        install::copy_files(self.ctx, target, &folder, replaceable, &self.task).await
    }

    pub async fn uninstall_undeclared_targets(&mut self, broken: &mut BrokenEntries) -> Result<()> {
        let declared = &self.project.flat.targets;
        let undeclared: Vec<InstalledTarget> = self
            .installed
            .targets
            .iter()
            .filter(|installed| {
                !declared
                    .iter()
                    .any(|flat| flat.target.name == installed.name)
            })
            .cloned()
            .collect();

        for installed in undeclared {
            if let Err(error) = self.uninstall(&installed).await {
                broken.push_broken_target(&installed.name, "remove", error);
                continue;
            }
            self.installed.remove(&installed.name);
            write_installed(&self.project.manifest_path, &self.installed).await?;
        }

        Ok(())
    }

    async fn uninstall(&self, installed: &InstalledTarget) -> Result<()> {
        self.blacklist.check(installed).await?;

        let root = self.root_path(&installed.root);
        install::remove_files(&installed.name, &root, &installed.files, &self.task).await?;
        remove_directory_if_empty(&root).await;

        Ok(())
    }

    async fn record(&mut self, installed: InstalledTarget) -> Result<()> {
        self.installed.set(installed);
        write_installed(&self.project.manifest_path, &self.installed).await?;

        Ok(())
    }

    fn root_path(&self, root: &Path) -> PathBuf {
        self.project.directory().join(root)
    }
}
