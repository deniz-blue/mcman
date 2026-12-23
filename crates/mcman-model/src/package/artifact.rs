use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};

const PRODUCED: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Text,
    "the file the build produces",
);
const DESTINATION: EntryDescription = EntryDescription::new(
    "destination",
    ValueKind::Text,
    "where to put it; the file name itself if left out",
);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageArtifact {
    pub from: RelativePath,
    pub to: Option<RelativePath>,
}

impl KdlNamedNode for PackageArtifact {
    const NODE_NAME: &'static str = "artifact";
    const MEANING: &'static str = "a file the build produces, and where to put it";
}

impl KdlRead for PackageArtifact {
    fn read(reader: &mut Reader) -> Self {
        let artifact = Self {
            from: reader
                .required_parsed_argument(&PRODUCED)
                .unwrap_or_default(),
            to: reader.parsed_argument(&DESTINATION),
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
