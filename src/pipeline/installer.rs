use std::path::{Path, PathBuf};

use miette::Result;

use crate::{
    context::AppContext,
    core::fs::remove_directory_if_empty,
    install::{self, write_installed, InstalledTarget, InstalledTargets},
    lockfile::Lockfile,
    output::TaskHandle,
    pipeline::Project,
};

pub struct TargetInstaller<'a> {
    pub ctx: &'a AppContext,
    pub project: &'a Project,
    pub lockfile: &'a Lockfile,
    pub installed: InstalledTargets,
    pub task: TaskHandle,
}

impl TargetInstaller<'_> {
    pub async fn install(&mut self, target: InstalledTarget) -> Result<()> {
        match self.installed.get(&target.name) {
            Some(previous) if previous.root != target.root => self.uninstall(previous).await?,
            Some(previous) => {
                let root = self.root_path(&previous.root);
                let stale = previous.paths_not_in(&target);
                install::remove_files(&previous.name, &root, &stale, &self.task).await?
            }
            None => {}
        }

        self.record(target.clone()).await?;

        let root = self.root_path(&target.root);
        install::copy_files(self.ctx, &target.name, &root, &target.files, &self.task).await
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
        let root = self.root_path(&installed.root);
        install::remove_files(&installed.name, &root, &installed.paths(), &self.task).await?;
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
