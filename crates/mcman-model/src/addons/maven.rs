use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const GROUP: EntryDescription =
    EntryDescription::new("group", ValueKind::Text, "the artifact's group id");
const ARTIFACT: EntryDescription = EntryDescription::new(
    "artifact",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Maven)),
    "the artifact id",
);
const REPOSITORY: EntryDescription = EntryDescription::new(
    "repository",
    ValueKind::Url,
    "the repository's address; Maven Central if left out",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Maven)),
    "the version to stay on; the newest release if left out",
);
const CLASSIFIER: EntryDescription = EntryDescription::new(
    "classifier",
    ValueKind::Text,
    "a variant of the artifact, such as all",
);
const EXTENSION: EntryDescription = EntryDescription::new(
    "extension",
    ValueKind::Text,
    "the file extension; jar if left out",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MavenAddon {
    pub group: String,
    pub artifact: String,
    pub repository: Option<String>,
    pub version: Option<String>,
    pub classifier: Option<String>,
    pub extension: Option<String>,
}

impl KdlVariant for MavenAddon {
    const TYPE_NAME: &'static str = "maven";
    const MEANING: &'static str = "a file from a Maven repository";
}

impl KdlRead for MavenAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            group: reader.required_argument_or_property(&GROUP),
            artifact: reader.required_argument_or_property(&ARTIFACT),
            repository: reader.property(&REPOSITORY),
            version: reader.property(&VERSION),
            classifier: reader.property(&CLASSIFIER),
            extension: reader.property(&EXTENSION),
        }
    }
}

impl KdlWrite for MavenAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.group.as_str());
        node.push(self.artifact.as_str());
        if let Some(repository) = &self.repository {
            node.push((REPOSITORY.name, repository.as_str()));
        }
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(classifier) = &self.classifier {
            node.push((CLASSIFIER.name, classifier.as_str()));
        }
        if let Some(extension) = &self.extension {
            node.push((EXTENSION.name, extension.as_str()));
        }
    }
}
