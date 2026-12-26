use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::NeoForge)),
    "NeoForge version",
)
.with_default("Version from `platform neoforge`, or latest stable");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeoForgeServerAddon {
    pub version: Option<String>,
}

impl KdlVariant for NeoForgeServerAddon {
    const TYPE_NAME: &'static str = "neoforge";
    const MEANING: &'static str = "NeoForge server, set up by its installer";
}

impl KdlRead for NeoForgeServerAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for NeoForgeServerAddon {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
