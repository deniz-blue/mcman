use std::io;

use mcman_io::process::noninteractive_command;
use mcman_model::{manifest::GitRequest, package::source::git::Git};
use miette::Diagnostic;
use thiserror::Error;

use crate::resolve::ProviderError;

#[derive(Debug, Error, Diagnostic)]
pub enum GitError {
    #[error("could not run `git`")]
    #[diagnostic(code(mcman::git_start))]
    Start {
        #[source]
        source: io::Error,
    },

    #[error("`git ls-remote {url}` failed")]
    #[diagnostic(code(mcman::git_failed))]
    Failed {
        url: String,
        #[help]
        stderr: String,
    },
}

pub async fn pin_git(request: &GitRequest) -> Result<Git, ProviderError> {
    Ok(Git {
        url: request.url.clone(),
        path: request.path.clone(),
        commit: commit_of(request).await?,
    })
}

async fn commit_of(request: &GitRequest) -> Result<String, ProviderError> {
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
    let output = noninteractive_command("git")
        .args(["ls-remote", "--", url])
        .args(patterns)
        .output()
        .await
        .map_err(|source| GitError::Start { source })?;

    if !output.status.success() {
        return Err(GitError::Failed {
            url: url.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
