use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::CurseForge)),
    "CurseForge project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::CurseForge)),
    "File ID. Can be missing (`latest`), `beta` or `alpha` to use latest file.",
)
.with_default("Latest version");

addon_source! {
    CurseForgeAddon("curseforge", "CurseForge project") {
        project: String = required_argument_or_property(PROJECT),
        version: Option<String> = property(VERSION),
    }
}
