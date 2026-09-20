use std::path::Path;

use crate::{
    core::kdl::{reject_node, KdlRead, KdlWrite, Reader},
    output::TaskHandle,
    package::build::{
        log::BuildLog,
        tasks::{execute::ExecuteError, BuildTask},
    },
};
use kdl::KdlNode;

pub mod log;
pub mod tasks;

const BUILD_NODES: &str = "execute";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageBuild {
    pub tasks: Vec<BuildTask>,
}

impl KdlRead for PackageBuild {
    fn read(reader: &mut Reader) -> Self {
        let mut build = Self::default();

        for child in reader.children() {
            match child.name().value() {
                "execute" => build.tasks.push(BuildTask::read(child, reader.errors())),
                _ => reject_node(child, reader.errors(), BUILD_NODES),
            }
        }

        build
    }
}

impl KdlWrite for PackageBuild {
    fn write(&self, node: &mut KdlNode) {
        for task in &self.tasks {
            node.ensure_children()
                .nodes_mut()
                .push(task.to_kdl(task.node_name()));
        }
    }
}

impl PackageBuild {
    pub async fn run(
        &self,
        workspace: &Path,
        log: &mut BuildLog,
        task: &TaskHandle,
    ) -> Result<(), ExecuteError> {
        for step in &self.tasks {
            match step {
                BuildTask::Execute(execute) => execute.run(workspace, log, task).await?,
            }
        }

        Ok(())
    }
}
