use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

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
    pub(super) fn on_cdn(path: &[&str]) -> Option<Self> {
        let ["plugins", _, project, "versions", version, _, _] = path else {
            return None;
        };

        Some(Self {
            project: (*project).to_owned(),
            version: Some((*version).to_owned()),
        })
    }

    pub fn page_of_file(address: &str) -> Option<Url> {
        let file = Url::parse(address).ok()?;
        let path: Vec<&str> = file.path_segments()?.collect();
        let ["plugins", owner, project, ..] = path.as_slice() else {
            return None;
        };

        Url::parse(&format!("https://hangar.papermc.io/{owner}/{project}")).ok()
    }

    pub(super) fn on_page(path: &[&str]) -> Option<Self> {
        let [owner, project, rest @ ..] = path else {
            return None;
        };
        if *owner == "api" {
            return None;
        }

        Some(Self {
            project: (*project).to_owned(),
            version: match rest {
                ["versions", version, ..] => Some((*version).to_owned()),
                _ => None,
            },
        })
    }
}
