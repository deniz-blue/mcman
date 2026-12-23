use kdl::KdlNode;
use mcman_kdl::{KdlNamedNode, KdlWrite};

use crate::package::build::steps::execute::ExecuteStep;

pub mod execute;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildStep {
    Execute(ExecuteStep),
}

impl BuildStep {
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
