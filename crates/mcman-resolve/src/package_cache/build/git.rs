use std::path::Path;

use mcman_io::relative_path::RelativePath;
use mcman_model::package::build::steps::execute::ExecuteStep;
use mcman_output::TaskHandle;

use crate::package_cache::build::{
    execute::{run_execute, ExecuteError},
    log::BuildLog,
};

pub struct Checkout<'a> {
    pub url: &'a str,
    pub commit: &'a str,
    pub folder: &'a RelativePath,
}

pub async fn fetch_git(
    checkout: Checkout<'_>,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<(), ExecuteError> {
    let into = workspace.join(checkout.folder);

    for (label, step) in fetch_steps(&checkout, &into) {
        run_execute(&step, label, workspace, log, parent).await?;
    }

    Ok(())
}

// Fetching a bare commit sha needs uploadpack.allowReachableSHA1InWant on the server;
// github and gitlab both have it on, but a self-hosted remote may not.
fn fetch_steps(checkout: &Checkout<'_>, into: &Path) -> Vec<(String, ExecuteStep)> {
    let at = into.display().to_string();
    let Checkout { url, commit, .. } = *checkout;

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
