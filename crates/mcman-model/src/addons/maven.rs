use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const GROUP: EntryDescription = EntryDescription::new("group", ValueKind::Text, "Maven group ID");
const ARTIFACT: EntryDescription = EntryDescription::new(
    "artifact",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Maven)),
    "Maven artifact ID",
);
const REPOSITORY: EntryDescription =
    EntryDescription::new("repository", ValueKind::Url, "Maven repository URL")
        .with_default("Maven Central");
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Maven)),
    "Version name",
)
.with_default("Latest release");
const CLASSIFIER: EntryDescription =
    EntryDescription::new("classifier", ValueKind::Text, "Artifact classifier");
const EXTENSION: EntryDescription =
    EntryDescription::new("extension", ValueKind::Text, "File extension").with_default("jar");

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
    const MEANING: &'static str = "Maven repository artifacts";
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
