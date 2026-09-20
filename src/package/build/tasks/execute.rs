use std::{
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
};

use futures::StreamExt;
use miette::Diagnostic;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_stream::wrappers::LinesStream;

use kdl::KdlNode;

use crate::{
    core::kdl::{KdlRead, KdlWrite, Reader},
    output::TaskHandle,
    package::build::log::{BuildLog, Pipe},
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

fn detail(log: &BuildLog) -> Option<String> {
    let mut parts = Vec::new();

    for pipe in [Pipe::Stderr, Pipe::Stdout] {
        let tail = log.tail(pipe);

        if !tail.is_empty() {
            parts.push(tail);
        }
    }

    if log.spilled() {
        parts.push(format!("the full output is in `{}`", log.path().display()));
    }

    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ExecuteTask {
    pub program: String,
    pub arguments: Vec<String>,
    pub directory: Option<PathBuf>,
    pub name: Option<String>,
}

impl KdlRead for ExecuteTask {
    fn read(reader: &mut Reader) -> Self {
        let command = reader.required_argument("command");
        let directory = reader.path_property("cd");

        let words = match shell_words::split(&command) {
            Ok(words) => words,
            Err(_) => {
                reader.reject(format!("`{command}` has an unbalanced quote"));
                Vec::new()
            }
        };

        let mut words = words.into_iter();
        let program = words.next().unwrap_or_default();
        let arguments: Vec<String> = words.collect();

        if program.is_empty() {
            reader.reject("`execute` needs a command to run".to_owned());
        }

        Self {
            program,
            arguments,
            directory,
            name: None,
        }
    }
}

impl KdlWrite for ExecuteTask {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.command());

        if let Some(directory) = &self.directory {
            node.push(("cd", directory.display().to_string()));
        }
    }
}

impl ExecuteTask {
    pub fn new(program: impl Into<String>, arguments: Vec<String>) -> Self {
        Self {
            program: program.into(),
            arguments,
            directory: None,
            name: None,
        }
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn command(&self) -> String {
        shell_words::join(std::iter::once(&self.program).chain(&self.arguments))
    }

    pub async fn run(
        &self,
        workspace: &Path,
        log: &mut BuildLog,
        task: &TaskHandle,
    ) -> Result<(), ExecuteError> {
        let command = self.command();
        let unit = task.task(self.name.clone().unwrap_or_else(|| command.clone()));

        let path = log.path().to_owned();
        let logged = |source| ExecuteError::Log {
            path: path.clone(),
            source,
        };

        let mut child = tokio::process::Command::new(&self.program)
            .args(&self.arguments)
            .current_dir(workspace.join(self.directory.clone().unwrap_or_default()))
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
            LinesStream::new(BufReader::new(stdout).lines()).map(|line| (Pipe::Stdout, line)),
            LinesStream::new(BufReader::new(stderr).lines()).map(|line| (Pipe::Stderr, line)),
        );

        while let Some((pipe, line)) = lines.next().await {
            let line = line.map_err(|source| ExecuteError::Output {
                command: command.clone(),
                source,
            })?;

            unit.line(line.clone());
            log.line(pipe, &line).await.map_err(logged)?;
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
                detail: detail(log),
            });
        }

        Ok(())
    }
}
