use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::version_request::VersionRequest;

use crate::addons::AddonKind;
use crate::value::ModelValue;

pub fn looks_like_version_id(pin: &str) -> bool {
    pin.len() == 8
        && pin.chars().all(|c| c.is_ascii_alphanumeric())
        && pin.chars().any(|c| c.is_ascii_alphabetic())
}

const ID: EntryDescription = EntryDescription::new(
    "id",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Modrinth)),
    "Modrinth project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Modrinth)),
    "Version name or ID. Can be missing (`latest`) or `beta` to use latest version.",
)
.with_default("Latest version");
const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::ModLoader),
    "Override platform filtering",
)
.with_default("auto");
const FILES: EntryDescription = EntryDescription::new(
    "files",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Modrinth)),
    "Override picked file",
)
.with_default("default");

addon_source! {
    ModrinthAddon("modrinth", "A Modrinth project") {
        id: String = required_argument_or_property(ID),
        version: Option<String> = property(VERSION),
        loader: Option<String> = property(LOADER),
        files: Vec<String> = list_property(FILES),
    }
}

impl ModrinthAddon {
    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version.as_deref())
    }
}
