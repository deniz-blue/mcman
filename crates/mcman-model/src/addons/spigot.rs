use mcman_kdl::{EntryDescription, ValueKind};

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
