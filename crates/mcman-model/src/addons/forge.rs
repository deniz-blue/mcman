use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::install::InstallKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Forge)),
    "Forge version",
)
.with_default("Version from `platform forge`, or Forge's latest");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeAddon {
    pub install: InstallKind,
    pub version: Option<String>,
}

impl KdlVariant for ForgeAddon {
    const TYPE_NAME: &'static str = "forge";
    const MEANING: &'static str = "Forge, set up by its installer as a server or a client";
}

impl KdlRead for ForgeAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            install: InstallKind::read(reader, Self::TYPE_NAME),
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for ForgeAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.install.name());
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
