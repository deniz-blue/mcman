use std::path::{Path, PathBuf};

use crate::{
    core::kdl::{KdlRead, KdlWrite, Reader},
    output::TaskHandle,
    package::build::{
        log::BuildLog,
        tasks::execute::{ExecuteError, ExecuteTask},
    },
};
use kdl::KdlNode;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Git {
    pub url: String,
    pub path: Option<PathBuf>,
}

impl KdlRead for Git {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument("repository url"),
            path: reader.path_property("path"),
        }
    }
}

impl KdlWrite for Git {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if let Some(path) = &self.path {
            node.push(("path", path.display().to_string()));
        }
    }
}

impl Git {
    pub fn destination(&self) -> &Path {
        match &self.path {
            Some(path) => path,
            None => Path::new(""),
        }
    }

    pub async fn run(
        &self,
        workspace: &Path,
        log: &mut BuildLog,
        task: &TaskHandle,
    ) -> Result<String, ExecuteError> {
        let checkout = workspace.join(self.destination());

        ExecuteTask::new(
            "git",
            vec![
                "clone".to_owned(),
                "--depth".to_owned(),
                "1".to_owned(),
                self.url.clone(),
                checkout.display().to_string(),
            ],
        )
        .named(format!("clone {}", self.url))
        .run(workspace, log, task)
        .await?;

        let command = format!("git -C {} rev-parse HEAD", checkout.display());

        let output = tokio::process::Command::new("git")
            .arg("-C")
            .arg(&checkout)
            .args(["rev-parse", "HEAD"])
            .output()
            .await
            .map_err(|source| ExecuteError::Start {
                command: command.clone(),
                source,
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();

            return Err(ExecuteError::Exited {
                command,
                status: output.status,
                detail: (!stderr.is_empty()).then_some(stderr),
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}
