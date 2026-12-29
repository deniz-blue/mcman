use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::install::InstallKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::NeoForge)),
    "NeoForge version",
)
.with_default("Version from `platform neoforge`, or latest stable");

addon_source! {
    NeoForgeAddon("neoforge", "NeoForge, set up by its installer as a server or a client") {
        install: InstallKind = install() => same,
        version: Option<String> = property(VERSION) => exact,
    }
}
