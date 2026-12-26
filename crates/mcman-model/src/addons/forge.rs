use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Forge)),
    "Forge version",
)
.with_default("Version from `platform forge`, or Forge's latest");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeServerAddon {
    pub version: Option<String>,
}

impl KdlVariant for ForgeServerAddon {
    const TYPE_NAME: &'static str = "forge";
    const MEANING: &'static str = "Forge server, set up by its installer";
}

impl KdlRead for ForgeServerAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for ForgeServerAddon {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
