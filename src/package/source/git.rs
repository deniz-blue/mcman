use crate::core::{
    kdl::{KdlNamedNode, KdlRead, KdlWrite, Reader},
    relative_path::RelativePath,
};
use kdl::KdlNode;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Git {
    pub url: String,
    pub path: RelativePath,
    pub commit: String,
}

impl KdlNamedNode for Git {
    const NODE_NAME: &'static str = "git";
}

impl KdlRead for Git {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument("repository url"),
            path: reader.parsed_property("path").unwrap_or_default(),
            commit: reader.required_property("commit"),
        }
    }
}

impl KdlWrite for Git {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if !self.path.is_root() {
            node.push(("path", self.path.to_string()));
        }
        node.push(("commit", self.commit.as_str()));
    }
}
