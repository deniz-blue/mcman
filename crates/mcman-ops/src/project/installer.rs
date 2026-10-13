use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mcman_io::{fs::remove_directory_if_empty, relative_path::RelativePath};
use mcman_model::lockfile::Lockfile;
use mcman_output::TaskHandle;
use miette::Result;

use crate::{
    context::AppContext,
    install::{self, write_installed, Blacklist, InstalledTarget, InstalledTargets},
    package_cache::ObjectFile,
    project::Project,
};

pub struct TargetInstaller<'a> {
    pub ctx: &'a AppContext,
    pub project: &'a Project,
    pub lockfile: &'a Lockfile,
    pub installed: InstalledTargets,
    pub blacklist: Blacklist,
    pub task: TaskHandle,
}

impl TargetInstaller<'_> {
    pub async fn install(
        &mut self,
        target: InstalledTarget,
        overwritten: &HashSet<RelativePath>,
    ) -> Result<()> {
        let previous = self.installed.get(&target.name);
        self.blacklist.check(&target).await?;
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
                let stale = previous.files_not_in(&target);
                install::remove_files(&previous.name, &root, &stale, &self.task).await?;
                &previous.files
            }
            None => &[],
        };

        let root = self.root_path(&target.root);
        install::copy_files(
            self.ctx,
            &target.name,
            &root,
            &target.files,
            recorded,
            overwritten,
            &self.task,
        )
        .await?;

        self.record(target).await
    }

    pub async fn uninstall_unlisted_targets(&mut self) -> Result<()> {
        let unlisted: Vec<InstalledTarget> = self
            .installed
            .targets
            .iter()
            .filter(|installed| self.lockfile.target(&installed.name).is_none())
            .cloned()
            .collect();

        for installed in unlisted {
            self.uninstall(&installed).await?;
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
