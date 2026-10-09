use kdl::KdlNode;
use mcman_kdl::{Errors, KdlNamedNode, KdlRead, KdlWrite};

use crate::package::build::steps::execute::ExecuteStep;

pub mod execute;

#[derive(Clone, Debug, PartialEq, Eq)]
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
