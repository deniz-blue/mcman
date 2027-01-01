use std::{io, path::Path};

use async_trait::async_trait;
use mcman_io::{process::noninteractive_command, relative_path::RelativePath};
use mcman_model::{
    addons::{git::GitAddon, AddonSource},
    lockfile::{Entry, File},
    package::{
        recipe::BuildRecipe,
        source::{git::Git, PinnedInput},
        ResolvedPackage,
    },
    platform::Platform,
};
use miette::Diagnostic;
use thiserror::Error;

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    artifacts::artifacts_of_selections,
    error::ProviderError,
    Resolved,
};

#[derive(Debug, Error, Diagnostic)]
pub enum GitError {
    #[error("could not run `git`")]
    #[diagnostic(code(mcman::git_start))]
    Start {
        #[source]
        source: io::Error,
    },

    #[error("`git {command} {url}` failed")]
    #[diagnostic(code(mcman::git_failed))]
    Failed {
        command: &'static str,
        url: String,
        #[help]
        stderr: String,
    },
}

#[async_trait]
impl ResolveAddon for GitAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let git = pin_git(self).await?;
        let resolved = AddonSource::Git(GitAddon {
            rev: Some(git.commit.clone()),
            ..self.clone()
        });
        let inputs = vec![PinnedInput::Git(git)];
        let artifacts = artifacts_of_selections(context.app, &inputs, false, &[]).await?;
        let checkout = ResolvedPackage {
            inputs,
            recipe: BuildRecipe {
                build: None,
                artifacts,
            },
            ..ResolvedPackage::default()
        };

        Ok(Resolved::new(resolved, checkout))
    }

    fn packages_from_lock(
        &self,
        entry: &Entry,
        _platforms: &[Platform],
    ) -> Option<Vec<ResolvedPackage>> {
        let git = Git {
            url: self.url.clone(),
            path: self.path.clone(),
            commit: self.rev.clone()?,
        };

        Some(vec![ResolvedPackage {
            inputs: vec![PinnedInput::Git(git)],
            recipe: BuildRecipe {
                build: None,
                artifacts: entry.output.iter().map(File::artifact).collect(),
            },
            ..ResolvedPackage::default()
        }])
    }
}

pub async fn pin_git(request: &GitAddon) -> Result<Git, ProviderError> {
    Ok(Git {
        url: request.url.clone(),
        path: request.path.clone(),
        commit: commit_of(request).await?,
    })
}

async fn commit_of(request: &GitAddon) -> Result<String, ProviderError> {
    let rev = request.rev.as_deref().unwrap_or("HEAD");

    if is_commit(rev) {
        return Ok(rev.to_owned());
    }

    let peeled = format!("{rev}^{{}}");
    let listing = ls_remote(&request.url, &[rev, &peeled]).await?;

    let refs: Vec<(&str, &str)> = listing
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();

    let candidates = [
        peeled.clone(),
        rev.to_owned(),
        format!("refs/tags/{peeled}"),
        format!("refs/tags/{rev}"),
        format!("refs/heads/{rev}"),
    ];

    candidates
        .iter()
        .find_map(|wanted| refs.iter().find(|(_, name)| name == wanted))
        .map(|(commit, _)| (*commit).to_owned())
        .ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: rev.to_owned(),
        })
}

fn is_commit(rev: &str) -> bool {
    matches!(rev.len(), 40 | 64) && rev.bytes().all(|byte| byte.is_ascii_hexdigit())
}

async fn ls_remote(url: &str, patterns: &[&str]) -> Result<String, GitError> {
    let mut arguments = vec!["ls-remote", "--", url];
    arguments.extend(patterns);

    run_git("ls-remote", url, &arguments).await
}

pub async fn files_in_commit(
    git: &Git,
    scratch_repository: &Path,
) -> Result<Vec<RelativePath>, ProviderError> {
    let at = scratch_repository.to_string_lossy();
    let (url, commit) = (git.url.as_str(), git.commit.as_str());

    run_git("init", url, &["init", "--quiet", &at]).await?;
    // A server without uploadpack.allowFilter ignores --filter and sends the blobs too.
    run_git(
        "fetch",
        url,
        &[
            "-C",
            &at,
            "fetch",
            "--quiet",
            "--depth",
            "1",
            "--filter=blob:none",
            "--",
            url,
            commit,
        ],
    )
    .await?;
    let listing = run_git(
        "ls-tree",
        url,
        &["-C", &at, "ls-tree", "-r", "-z", "FETCH_HEAD"],
    )
    .await?;

    listing
        .split('\0')
        .filter_map(|line| line.split_once('\t'))
        .filter(|(header, _)| header.split(' ').nth(1) == Some("blob"))
        .map(|(_, path)| Ok(git.path.join(&RelativePath::parse(path)?)))
        .collect()
}

pub async fn run_git(
    command: &'static str,
    url: &str,
    arguments: &[&str],
) -> Result<String, GitError> {
    let output = noninteractive_command("git")
        .args(arguments)
        .output()
        .await
        .map_err(|source| GitError::Start { source })?;

    if !output.status.success() {
        return Err(GitError::Failed {
            command,
            url: url.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
