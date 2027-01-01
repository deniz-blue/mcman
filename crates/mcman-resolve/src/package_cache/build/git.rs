use std::path::Path;

use mcman_io::fs::{
    files_under, is_executable, make_executable, metadata, reflink_or_copy, GIT_DIRECTORY,
};
use mcman_model::package::build::steps::execute::ExecuteStep;
use mcman_output::TaskHandle;
use miette::{IntoDiagnostic, Result};

use crate::package_cache::build::{
    execute::{run_execute, ExecuteError},
    log::BuildLog,
};

pub struct Checkout<'a> {
    pub url: &'a str,
    pub from: &'a str,
    pub commit: &'a str,
}

pub async fn fetch_git(
    checkout: Checkout<'_>,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<(), ExecuteError> {
    for (label, step) in fetch_steps(&checkout, workspace) {
        run_execute(&step, label, workspace, log, parent).await?;
    }

    Ok(())
}

pub async fn copy_out(selected: &Path, into: &Path) -> Result<()> {
    if !metadata(selected).await?.is_dir() {
        let name = selected.file_name().unwrap_or_default();

        return copy_with_mode(selected, &into.join(name)).await;
    }

    for source in files_under(selected, &[GIT_DIRECTORY])? {
        let inside = source.strip_prefix(selected).into_diagnostic()?;
        copy_with_mode(&source, &into.join(inside)).await?;
    }

    Ok(())
}

async fn copy_with_mode(source: &Path, destination: &Path) -> Result<()> {
    reflink_or_copy(source, destination).await?;
    if is_executable(&metadata(source).await?) {
        make_executable(destination).await?;
    }

    Ok(())
}

fn fetch_steps(checkout: &Checkout<'_>, into: &Path) -> Vec<(String, ExecuteStep)> {
    let at = into.display().to_string();
    let Checkout { url, from, commit } = *checkout;

    vec![
        git_step(&["init", "--quiet", &at], format!("init {url}")),
        git_step(
            &["-C", &at, "fetch", "--depth", "1", "--", from, commit],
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
