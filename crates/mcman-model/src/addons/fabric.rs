use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

pub(super) const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Fabric)),
    "Fabric loader version",
)
.with_default("Version from `platform fabric`, or latest stable");
const INSTALLER: EntryDescription = EntryDescription::new(
    "installer",
    ValueKind::Domain(&ModelValue::FabricInstallerVersion),
    "Fabric installer version",
)
.with_default("Latest stable version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabricLoaderAddon {
    pub loader: Option<String>,
    pub installer: Option<String>,
}

impl KdlVariant for FabricLoaderAddon {
    const TYPE_NAME: &'static str = "fabric";
    const MEANING: &'static str = "Fabric server launcher";
}

impl KdlRead for FabricLoaderAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            loader: reader.property(&LOADER),
            installer: reader.property(&INSTALLER),
        }
    }
}

impl KdlWrite for FabricLoaderAddon {
    fn write(&self, node: &mut KdlNode) {
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
        if let Some(installer) = &self.installer {
            node.push((INSTALLER.name, installer.as_str()));
        }
    }
}
