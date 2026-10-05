use kdl::KdlNode;

use crate::core::{
    kdl::{KdlRead, KdlWrite, Reader},
    relative_path::RelativePath,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageArtifact {
    pub from: RelativePath,
    pub to: Option<RelativePath>,
}

impl KdlRead for PackageArtifact {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: reader
                .required_parsed_argument("source path")
                .unwrap_or_default(),
            to: reader.parsed_argument(),
        }
    }
}

impl KdlWrite for PackageArtifact {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string());

        if let Some(to) = &self.to {
            node.push(to.to_string());
        }
    }
}

impl PackageArtifact {
    pub fn destination(&self) -> RelativePath {
        match &self.to {
            Some(to) => to.clone(),
            None => self.from.without_parent(),
        }
    }
}
