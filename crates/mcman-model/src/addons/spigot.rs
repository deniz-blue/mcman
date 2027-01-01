use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

use crate::addons::AddonKind;
use crate::value::ModelValue;

const RESOURCE: EntryDescription = EntryDescription::new(
    "resource",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Spigot)),
    "SpigotMC resource ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Spigot)),
    "Version ID",
)
.with_default("Latest version");

addon_source! {
    SpigotAddon("spigot", "SpigotMC plugin") {
        resource: String = required_id_argument_or_property(RESOURCE) => same,
        version: Option<String> = id_property(VERSION) => exact,
    }
}

pub fn resource_id(written: &str) -> Option<u64> {
    written.rsplit('.').next()?.parse().ok()
}

impl SpigotAddon {
    pub(super) fn on_page(path: &[&str], page: &Url) -> Option<Self> {
        let ["resources", resource, ..] = path else {
            return None;
        };

        Some(Self {
            resource: resource_id(resource)?.to_string(),
            version: page
                .query_pairs()
                .find(|(name, _)| name == "version")
                .map(|(_, version)| version.into_owned())
                .filter(|version| version.parse::<u64>().is_ok()),
        })
    }

    pub fn page(&self) -> Option<Url> {
        let resource = resource_id(&self.resource)?;

        Url::parse(&format!("https://www.spigotmc.org/resources/{resource}/")).ok()
    }
}
