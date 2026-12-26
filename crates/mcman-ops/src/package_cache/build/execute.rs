use std::{
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
};

use futures::StreamExt;
use mcman_io::process::noninteractive_command;
use mcman_model::package::build::steps::execute::ExecuteStep;
use mcman_output::TaskHandle;
use miette::Diagnostic;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_stream::wrappers::SplitStream;

use crate::package_cache::build::{
    log::BuildLog,
    tail::{OutputTail, Pipe},
};

#[derive(Debug, Error, Diagnostic)]
pub enum ExecuteError {
    #[error("could not start `{command}`")]
    #[diagnostic(code(mcman::execute_start))]
    Start {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("could not read what `{command}` wrote")]
    #[diagnostic(code(mcman::execute_output))]
    Output {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("could not read the exit status of `{command}`")]
    #[diagnostic(code(mcman::execute_status))]
    Status {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("could not write `{}`", .path.display())]
    #[diagnostic(code(mcman::execute_log))]
    Log {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("`{command}` exited with {status}")]
    #[diagnostic(code(mcman::execute_failed))]
    Exited {
        command: String,
        status: ExitStatus,
        #[help]
        detail: Option<String>,
    },
}

fn detail(tail: &OutputTail, log: &BuildLog) -> Option<String> {
    let output = [Pipe::Stderr, Pipe::Stdout]
        .into_iter()
        .map(|pipe| tail.text(pipe))
        .filter(|text| !text.is_empty());
    let spilled = log
        .spilled()
        .then(|| format!("the full output is in `{}`", log.path().display()));
    let parts: Vec<String> = output.chain(spilled).collect();

    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

pub async fn run_execute(
    step: &ExecuteStep,
    label: String,
    workspace: &Path,
    log: &mut BuildLog,
    parent: &TaskHandle,
) -> Result<(), ExecuteError> {
    let command = step.command();
    let task = parent.task(label);

    let path = log.path().to_owned();
    let logged = |source| ExecuteError::Log {
        path: path.clone(),
        source,
    };

    let directory = workspace.join(&step.directory);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|source| ExecuteError::Start {
            command: command.clone(),
            source,
        })?;

    let mut child = noninteractive_command(&step.program)
        .args(&step.arguments)
        .current_dir(directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| ExecuteError::Start {
            command: command.clone(),
            source,
        })?;

    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");

    let mut lines = futures::stream::select(
        SplitStream::new(BufReader::new(stdout).split(b'\n')).map(|line| (Pipe::Stdout, line)),
        SplitStream::new(BufReader::new(stderr).split(b'\n')).map(|line| (Pipe::Stderr, line)),
    );

    let mut tail = OutputTail::default();

    while let Some((pipe, line)) = lines.next().await {
        let line = line.map_err(|source| ExecuteError::Output {
            command: command.clone(),
            source,
        })?;
        let line = String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(&line)).into_owned();

        tail.push(pipe, &line);
        log.line(&line).await.map_err(logged)?;
        task.append_output(line);
    }

    let status = child.wait().await.map_err(|source| ExecuteError::Status {
        command: command.clone(),
        source,
    })?;

    log.flush().await.map_err(logged)?;

    if !status.success() {
        return Err(ExecuteError::Exited {
            command,
            status,
            detail: detail(&tail, log),
        });
    }

    Ok(())
}
