use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Hangar)),
    "Hangar project slug",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Hangar)),
    "Version name",
)
.with_default("Latest release");

addon_source! {
    HangarAddon("hangar", "Hangar plugin") {
        project: String = required_argument_or_property(PROJECT) => same,
        version: Option<String> = property(VERSION) => exact,
    }
}

impl HangarAddon {
    pub(super) fn on_page(path: &[&str]) -> Option<Self> {
        let [_, project, rest @ ..] = path else {
            return None;
        };

        Some(Self {
            project: (*project).to_owned(),
            version: match rest {
                ["versions", version, ..] => Some((*version).to_owned()),
                _ => None,
            },
        })
    }
}
