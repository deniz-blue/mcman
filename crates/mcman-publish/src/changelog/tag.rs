use std::path::Path;

use mcman_model::lockfile::{lockfile_path, Lockfile};
use mcman_resolve::{
    git::{run_git, GitError},
    locking::LockedLines,
    project::Project,
    selection::declared_target,
};
use miette::{IntoDiagnostic, Result};

use crate::changelog::PreviousRelease;

pub(super) struct Tag<'a> {
    pub folder: &'a str,
    pub name: &'a str,
}

impl Tag<'_> {
    pub async fn release_of(&self, manifest: &Path, target: &str) -> Result<PreviousRelease> {
        let not_found = |reason: String| Ok(PreviousRelease::NotFound { reason });
        let without_the_target = || not_found(format!("`{}` has no `{target}` target", self.name));

        let Some(text) = self.text_of(manifest).await.into_diagnostic()? else {
            return without_the_target();
        };
        let lockfile = match self.lockfile_of(manifest).await? {
            Ok(lockfile) => lockfile,
            Err(reason) => return not_found(reason),
        };
        let Ok(project) = Project::from_text(manifest.to_owned(), text) else {
            return not_found(format!("the `mcman.kdl` at `{}` cannot be read", self.name));
        };
        let Ok(declared) = declared_target(&project.flat, target) else {
            return without_the_target();
        };

        Ok(PreviousRelease::Tagged {
            tag: self.name.to_owned(),
            target: LockedLines::of(&lockfile).target(declared),
        })
    }

    async fn lockfile_of(&self, manifest: &Path) -> Result<Result<Lockfile, String>> {
        let name = self.name;
        let path = lockfile_path(manifest);
        let Some(text) = self.text_of(&path).await.into_diagnostic()? else {
            return Ok(Err(format!("`{name}` has no `mcman.lock`")));
        };

        Ok(
            match Lockfile::parse(&format!("{name}:mcman.lock"), &text) {
                Ok(Some(lockfile)) => Ok(lockfile),
                Ok(None) => Err(format!(
                    "the `mcman.lock` at `{name}` is from an older mcman"
                )),
                Err(_) => Err(format!("the `mcman.lock` at `{name}` cannot be read")),
            },
        )
    }

    async fn text_of(&self, file: &Path) -> Result<Option<String>, GitError> {
        let reference = format!("refs/tags/{}", self.name);
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let listing = ["-C", self.folder, "ls-tree", &reference, "--", &name];
        if run_git("ls-tree", self.folder, &listing).await?.is_empty() {
            return Ok(None);
        }
        let blob = format!("{reference}:./{name}");
        let reading = ["-C", self.folder, "cat-file", "blob", &blob];

        run_git("cat-file", self.folder, &reading).await.map(Some)
    }
}
