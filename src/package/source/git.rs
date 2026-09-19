use std::path::{Path, PathBuf};

use miette::{bail, IntoDiagnostic, Result};

use crate::{
    core::kdl::{KdlRead, KdlWrite, Reader},
    output::Task,
    package::build::{log::BuildLog, tasks::execute::ExecuteTask},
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

    pub async fn run(&self, workspace: &Path, log: &mut BuildLog, task: &Task) -> Result<String> {
        let checkout = workspace.join(self.destination());

        ExecuteTask::new(
            format!("clone {}", self.url),
            "git",
            vec![
                "clone".to_owned(),
                "--depth".to_owned(),
                "1".to_owned(),
                self.url.clone(),
                checkout.display().to_string(),
            ],
        )
        .run(workspace, log, task)
        .await?;

        let output = tokio::process::Command::new("git")
            .arg("-C")
            .arg(&checkout)
            .args(["rev-parse", "HEAD"])
            .output()
            .await
            .into_diagnostic()?;

        if !output.status.success() {
            bail!("`{}` has no commit to read", self.url);
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}
