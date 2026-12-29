use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const REPOSITORY: EntryDescription = EntryDescription::new(
    "repository",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::GitHub)),
    "GitHub repository as `owner/name`",
);
pub(super) const TAG: EntryDescription = EntryDescription::new(
    "tag",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::GitHub)),
    "Release tag",
)
.with_default("Latest release");
const ASSET: EntryDescription = EntryDescription::new(
    "asset",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::GitHub)),
    "File name, `*` matches anything. Required if the release has multiple files.",
)
.with_default("Only file in the release");

addon_source! {
    GitHubAddon("github", "GitHub release files") {
        repository: String = required_argument_or_property(REPOSITORY) => same,
        tag: Option<String> = property(TAG) => exact,
        asset: Option<String> = property(ASSET) => glob,
    }
}
