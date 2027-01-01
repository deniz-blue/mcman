use std::{path::Path, sync::Arc};

use mcman_io::{
    fs::{first_link_leaving, GIT_DIRECTORY},
    process::noninteractive_command,
    relative_path::RelativePath,
};
use mcman_model::{addons::git::abbreviated_commit, lockfile::File};
use mcman_store::Store;
use tempfile::TempDir;
use tokio::sync::OnceCell;

use crate::{
    error::ProviderError,
    fetched_this_run::{cell_of, FetchedOnce},
    git::{output_of, GitError},
};

#[derive(Default)]
pub struct GitClones(FetchedOnce<ClonedCommit, Arc<GitClone>>);

#[derive(Clone, PartialEq, Eq, Hash)]
struct ClonedCommit {
    url: String,
    commit: String,
}

pub struct GitClone {
    cloned: ClonedCommit,
    folder: TempDir,
    checked_out: OnceCell<()>,
}

enum ObjectInCommit {
    Folder { tree: String },
    File,
    LinkOutside { target: String },
    Nothing,
}

impl GitClones {
    pub async fn of(
        &self,
        store: &Store,
        url: &str,
        commit: &str,
    ) -> Result<Arc<GitClone>, ProviderError> {
        let cloned = ClonedCommit {
            url: url.to_owned(),
            commit: commit.to_owned(),
        };

        cell_of(&self.0, cloned.clone())
            .get_or_try_init(|| GitClone::fetch(store, cloned))
            .await
            .cloned()
    }
}

impl GitClone {
    async fn fetch(store: &Store, cloned: ClonedCommit) -> Result<Arc<Self>, ProviderError> {
        let clone = Self {
            cloned,
            folder: store.tmp()?,
            checked_out: OnceCell::new(),
        };
        let ClonedCommit { url, commit } = &clone.cloned;

        clone.git("init", &["init", "--quiet"]).await?;
        clone
            .git("remote add", &["remote", "add", "--", "origin", url])
            .await?;
        // A server without uploadpack.allowFilter ignores --filter and sends the blobs too.
        // Fetching a bare commit sha needs uploadpack.allowReachableSHA1InWant on the server;
        // github and gitlab both have it on, but a self-hosted remote may not.
        let fetch = [
            "fetch",
            "--quiet",
            "--depth",
            "1",
            "--filter=blob:none",
            "--",
            "origin",
            commit,
        ];
        clone.git("fetch", &fetch).await?;

        Ok(Arc::new(clone))
    }

    pub async fn files_at(&self, path: &RelativePath) -> Result<Vec<File>, ProviderError> {
        let tree = if path.is_root() {
            "FETCH_HEAD".to_owned()
        } else {
            match self.object_at(path).await? {
                ObjectInCommit::Folder { tree } => tree,
                ObjectInCommit::File => return Ok(vec![File::at(path.without_parent())]),
                ObjectInCommit::LinkOutside { target } => {
                    return Err(self.leads_outside(path.to_string(), target).into())
                }
                ObjectInCommit::Nothing => return Err(self.nothing_at(path).into()),
            }
        };
        let listing = self.git("ls-tree", &["ls-tree", "-r", "-z", &tree]).await?;

        listing
            .split('\0')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(header, _)| header.split(' ').nth(1) == Some("blob"))
            .map(|(_, path)| Ok(File::at(RelativePath::parse(path)?)))
            .collect()
    }

    pub async fn checked_out(&self, taken: &Path) -> Result<&Path, ProviderError> {
        self.checked_out
            .get_or_try_init(|| self.check_out())
            .await?;
        let folder = self.folder.path();
        let Some(found) = first_link_leaving(folder, taken, &[GIT_DIRECTORY])? else {
            return Ok(folder);
        };
        let link = found.link.display().to_string();

        Err(self
            .leads_outside(link, found.target.display().to_string())
            .into())
    }

    async fn check_out(&self) -> Result<(), GitError> {
        self.git("checkout", &["checkout", "--quiet", "FETCH_HEAD"])
            .await?;

        Ok(())
    }

    async fn object_at(&self, path: &RelativePath) -> Result<ObjectInCommit, GitError> {
        let mut process = self.command();
        process.args([
            "cat-file",
            "--batch-check=%(objectname) %(objecttype)",
            "--follow-symlinks",
        ]);
        let asked = format!("FETCH_HEAD:{path}\n");
        let answer = output_of("cat-file", &self.cloned.url, process, Some(&asked)).await?;
        let mut lines = answer.lines();
        let first = lines.next().unwrap_or_default();

        if first.starts_with("symlink ") {
            let target = lines.next().unwrap_or_default().to_owned();

            return Ok(ObjectInCommit::LinkOutside { target });
        }

        Ok(match first.split_once(' ') {
            Some((tree, "tree")) => ObjectInCommit::Folder {
                tree: tree.to_owned(),
            },
            Some((_, "blob")) => ObjectInCommit::File,
            Some(_) | None => ObjectInCommit::Nothing,
        })
    }

    async fn git(&self, command: &'static str, arguments: &[&str]) -> Result<String, GitError> {
        let mut process = self.command();
        process.args(arguments);

        output_of(command, &self.cloned.url, process, None).await
    }

    fn command(&self) -> tokio::process::Command {
        let mut process = noninteractive_command("git");
        process.arg("-C").arg(self.folder.path());

        process
    }

    fn leads_outside(&self, link: String, target: String) -> GitError {
        GitError::LinkOutside {
            url: self.cloned.url.clone(),
            link,
            target,
        }
    }

    fn nothing_at(&self, path: &RelativePath) -> GitError {
        GitError::NothingAt {
            url: self.cloned.url.clone(),
            commit: abbreviated_commit(&self.cloned.commit).to_owned(),
            path: path.to_string(),
        }
    }
}
