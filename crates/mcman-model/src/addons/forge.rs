use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::install::InstallKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Forge)),
    "Forge version",
)
.with_default("Version from `platform forge`, or Forge's latest");

addon_source! {
    ForgeAddon("forge", "Forge, set up by its installer as a server or a client") {
        install: InstallKind = install() => same,
        version: Option<String> = property(VERSION) => exact,
    }
}
