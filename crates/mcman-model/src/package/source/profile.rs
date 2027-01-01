use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlNamedNode, KdlWrite};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabricProfile {
    pub path: RelativePath,
    pub minecraft: String,
    pub loader: String,
}

impl KdlNamedNode for FabricProfile {
    const NODE_NAME: &'static str = "fabric-profile";
    const MEANING: &'static str = "the launcher's description of a Fabric version";
}

impl KdlWrite for FabricProfile {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.path.to_string());
        node.push(("minecraft", self.minecraft.as_str()));
        node.push(("loader", self.loader.as_str()));
    }
}
