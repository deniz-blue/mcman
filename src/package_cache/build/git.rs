use std::path::Path;

use crate::{
    output::TaskHandle,
    package::{build::steps::execute::ExecuteStep, source::git::Git},
    package_cache::build::{
        execute::{run_execute, ExecuteError},
        log::BuildLog,
    },
};

pub async fn fetch_git(
    git: &Git,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<(), ExecuteError> {
    let checkout = workspace.join(&git.path);

    for (label, step) in fetch_steps(git, &checkout) {
        run_execute(&step, label, workspace, log, parent).await?;
    }

    Ok(())
}

// Fetching a bare commit sha needs uploadpack.allowReachableSHA1InWant on the server;
// github and gitlab both have it on, but a self-hosted remote may not.
fn fetch_steps(git: &Git, checkout: &Path) -> Vec<(String, ExecuteStep)> {
    let at = checkout.display().to_string();
    let url = git.url.as_str();
    let commit = git.commit.as_str();

    vec![
        git_step(&["init", "--quiet", &at], format!("init {url}")),
        git_step(
            &["-C", &at, "fetch", "--depth", "1", "--", url, commit],
            format!("fetch {commit}"),
        ),
        git_step(
            &["-C", &at, "checkout", "--quiet", "FETCH_HEAD"],
            format!("checkout {commit}"),
        ),
    ]
}

fn git_step(arguments: &[&str], label: String) -> (String, ExecuteStep) {
    let arguments = arguments
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect();

    (label, ExecuteStep::new("git", arguments))
}
