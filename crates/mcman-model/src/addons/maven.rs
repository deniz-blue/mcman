use mcman_kdl::{EntryDescription, ValueKind};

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

addon_source! {
    MavenAddon("maven", "Maven repository artifacts") {
        group: String = required_argument_or_property(GROUP) => same,
        artifact: String = required_argument_or_property(ARTIFACT) => same,
        repository: Option<String> = property(REPOSITORY) => same,
        version: Option<String> = property(VERSION) => exact,
        classifier: Option<String> = property(CLASSIFIER) => same,
        extension: Option<String> = property(EXTENSION) => same,
    }
}
