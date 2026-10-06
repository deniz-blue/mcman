use kdl::KdlNode;

use crate::{
    core::kdl::{Errors, KdlNamedNode, KdlRead, KdlWrite},
    package::build::steps::execute::ExecuteStep,
};

pub mod execute;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BuildStep {
    Execute(ExecuteStep),
}

impl BuildStep {
    pub(crate) fn read(node: &KdlNode, errors: &mut Errors) -> Option<Self> {
        match node.name().value() {
            ExecuteStep::NODE_NAME => Some(Self::Execute(ExecuteStep::read_node(node, errors))),
            _ => None,
        }
    }

    pub fn node_name(&self) -> &'static str {
        match self {
            Self::Execute(_) => ExecuteStep::NODE_NAME,
        }
    }
}

impl KdlWrite for BuildStep {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Execute(execute) => execute.write(node),
        }
    }
}
