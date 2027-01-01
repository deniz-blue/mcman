mod clones;

use std::{io, process::Stdio};

use async_trait::async_trait;
use mcman_io::process::noninteractive_command;
use mcman_model::addons::{git::GitAddon, AddonSource};
use miette::Diagnostic;
use thiserror::Error;
use tokio::{io::AsyncWriteExt, process::Command};

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

pub use clones::{GitClone, GitClones};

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

    #[error("nothing at `{path}` in `{url}` at commit {commit}")]
    #[diagnostic(
        code(mcman::git_nothing_at_path),
        help("`path=` is the folder or file of the repository to take, to put the repository in a folder write `dir \"{path}\" {{ … }}`")
    )]
    NothingAt {
        url: String,
        commit: String,
        path: String,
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
        let commit = commit_of(self).await?;
        let clones = &context.app.git_clones;
        let clone = clones.of(&context.app.store, &self.url, &commit).await?;
        let files = clone.files_at(&self.path).await?;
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

pub async fn run_git(
    command: &'static str,
    url: &str,
    arguments: &[&str],
) -> Result<String, GitError> {
    let mut process = noninteractive_command("git");
    process.args(arguments);

    output_of(command, url, process, None).await
}

async fn output_of(
    command: &'static str,
    url: &str,
    mut process: Command,
    input: Option<&str>,
) -> Result<String, GitError> {
    let start = |source| GitError::Start { source };
    if input.is_some() {
        process.stdin(Stdio::piped());
    }
    let mut running = process
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(start)?;
    if let (Some(mut stdin), Some(input)) = (running.stdin.take(), input) {
        stdin.write_all(input.as_bytes()).await.map_err(start)?;
    }
    let output = running.wait_with_output().await.map_err(start)?;

    if !output.status.success() {
        return Err(GitError::Failed {
            command,
            url: url.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
