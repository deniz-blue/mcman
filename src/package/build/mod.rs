use crate::{
    core::kdl::{push_child, reject_node, KdlNamedNode, KdlRead, KdlWrite, Reader},
    package::build::steps::{execute::ExecuteStep, BuildStep},
};
use kdl::KdlNode;

pub mod steps;

const BUILD_NODES: &[&str] = &[ExecuteStep::NODE_NAME];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageBuild {
    pub steps: Vec<BuildStep>,
}

impl KdlNamedNode for PackageBuild {
    const NODE_NAME: &'static str = "build";
}

impl KdlRead for PackageBuild {
    fn read(reader: &mut Reader) -> Self {
        let mut build = Self::default();

        for child in reader.children() {
            let errors = reader.errors();

            match BuildStep::read(child, errors) {
                Some(step) => build.steps.push(step),
                None => reject_node(child, errors, BUILD_NODES),
            }
        }

        build
    }
}

impl KdlWrite for PackageBuild {
    fn write(&self, node: &mut KdlNode) {
        for step in &self.steps {
            push_child(node, step.to_kdl(step.node_name()));
        }
    }
}
