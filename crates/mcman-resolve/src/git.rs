use std::{io, path::Path};

use async_trait::async_trait;
use mcman_io::{
    fs::{first_link_leaving, GIT_DIRECTORY},
    process::noninteractive_command,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{git::GitAddon, AddonSource},
    lockfile::File,
};
use miette::Diagnostic;
use thiserror::Error;

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

#[derive(Debug, Error, Diagnostic)]
pub enum GitError {
    #[error("could not run `git`")]
    #[diagnostic(code(mcman::git_start))]
    Start {
        #[source]
        source: io::Error,
    },

    #[error("`{link}` in `{url}` links to `{target}`, which is not part of the repository")]
    #[diagnostic(code(mcman::git_link_outside))]
    LinkOutside {
        url: String,
        link: String,
        target: String,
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

pub fn refuse_outward_links(url: &str, repository: &Path) -> miette::Result<()> {
    let Some(found) = first_link_leaving(repository, &[GIT_DIRECTORY])? else {
        return Ok(());
    };

    Err(GitError::LinkOutside {
        url: url.to_owned(),
        link: found.link.display().to_string(),
        target: found.target.display().to_string(),
    }
    .into())
}

#[async_trait]
impl ResolveAddon for GitAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let commit = commit_of(self).await?;
        let scratch_repository = context.app.store.tmp()?;
        let files = files_in_commit(self, &commit, scratch_repository.path()).await?;
        let resolved = AddonSource::Git(GitAddon {
            rev: Some(commit),
            ..self.clone()
        });

        Ok(ResolvedAddon::new(resolved, files))
    }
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

async fn files_in_commit(
    addon: &GitAddon,
    commit: &str,
    scratch_repository: &Path,
) -> Result<Vec<File>, ProviderError> {
    let at = scratch_repository.to_string_lossy();
    let url = addon.url.as_str();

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
        .map(|(_, path)| Ok(File::at(RelativePath::parse(path)?)))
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
