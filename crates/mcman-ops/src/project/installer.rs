use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mcman_io::{fs::remove_directory_if_empty, relative_path::RelativePath};
use mcman_output::TaskHandle;
use miette::Result;

use crate::{
    broken::BrokenEntries,
    context::AppContext,
    install::{
        self, write_installed, Blacklist, InstalledTarget, InstalledTargets, LocalFolder, SeenFiles,
    },
    package_cache::ObjectFile,
    project::Project,
};

pub struct TargetInstaller<'a> {
    pub ctx: &'a AppContext,
    pub project: &'a Project,
    pub installed: InstalledTargets,
    pub blacklist: Blacklist,
    pub task: TaskHandle,
    pub seen: SeenFiles,
}

impl TargetInstaller<'_> {
    pub async fn place_files(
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
        install::copy_files(
            self.ctx,
            &target.name,
            &folder,
            &target.files,
            recorded,
            overwritten,
            &self.task,
        )
        .await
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
                broken.push_target(&installed.name, "remove", error);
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

    pub async fn record(&mut self, installed: InstalledTarget) -> Result<()> {
        self.installed.set(installed);
        write_installed(&self.project.manifest_path, &self.installed).await?;

        Ok(())
    }

    fn root_path(&self, root: &Path) -> PathBuf {
        self.project.directory().join(root)
    }
}
