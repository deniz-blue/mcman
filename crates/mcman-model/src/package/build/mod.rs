use kdl::KdlNode;
use mcman_kdl::{push_child, ChildNode, KdlNamedNode, KdlRead, KdlWrite, Reader};

use crate::package::build::steps::{execute::ExecuteStep, BuildStep};

pub mod steps;

const BUILD_CHILDREN: &[ChildNode<PackageBuild>] =
    &[ChildNode::of::<ExecuteStep>(|build, node, errors| {
        let step = ExecuteStep::read_node(node, errors);
        build.steps.push(BuildStep::Execute(step));
    })];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageBuild {
    pub steps: Vec<BuildStep>,
}

impl KdlNamedNode for PackageBuild {
    const NODE_NAME: &'static str = "build";
    const MEANING: &'static str = "runs commands that build the package";
}

impl KdlRead for PackageBuild {
    fn read(reader: &mut Reader) -> Self {
        let mut build = Self::default();

        reader.children_by(&mut build, BUILD_CHILDREN);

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
