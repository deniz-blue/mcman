use std::path::Path;

use mcman_model::package::build::{steps::BuildStep, PackageBuild};
use mcman_output::TaskHandle;

mod execute;
mod git;
mod log;
mod tail;

pub use execute::ExecuteError;
pub use git::fetch_git;
pub use log::BuildLog;

use execute::run_execute;

pub async fn run_build(
    build: &PackageBuild,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<(), ExecuteError> {
    for step in &build.steps {
        match step {
            BuildStep::Execute(execute) => {
                run_execute(execute, execute.command(), workspace, log, parent).await?;
            }
        }
    }

    Ok(())
}
