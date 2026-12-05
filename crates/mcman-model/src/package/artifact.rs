use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlNamedNode, KdlRead, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageArtifact {
    pub from: RelativePath,
    pub to: Option<RelativePath>,
}

impl KdlNamedNode for PackageArtifact {
    const NODE_NAME: &'static str = "artifact";
}

impl KdlRead for PackageArtifact {
    fn read(reader: &mut Reader) -> Self {
        let artifact = Self {
            from: reader
                .required_parsed_argument("source path")
                .unwrap_or_default(),
            to: reader.parsed_argument(),
        };

        if artifact.to.is_none() && artifact.from.file_name().is_none() {
            reader.reject(
                "`artifact` needs a destination when its source has no file name".to_owned(),
            );
        }

        artifact
    }
}

impl KdlWrite for PackageArtifact {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string());

        if let Some(to) = self
            .to
            .as_ref()
            .filter(|to| **to != self.from.without_parent())
        {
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
