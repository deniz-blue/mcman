use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::install::{InstallKind, INSTALL};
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
    "Fabric installer version, for a server",
)
.with_default("Latest stable version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabricAddon {
    pub install: InstallKind,
    pub loader: Option<String>,
    pub installer: Option<String>,
}

impl KdlVariant for FabricAddon {
    const TYPE_NAME: &'static str = "fabric";
    const MEANING: &'static str = "Fabric, as a server or a client";
}

impl KdlRead for FabricAddon {
    fn read(reader: &mut Reader) -> Self {
        let install = InstallKind::read(reader, Self::TYPE_NAME);
        let loader = reader.property(&LOADER);
        let installer = reader
            .only_with(
                &INSTALL,
                InstallKind::Server.name(),
                install == InstallKind::Server,
                |reader| reader.property(&INSTALLER),
            )
            .flatten();

        Self {
            install,
            loader,
            installer,
        }
    }
}

impl KdlWrite for FabricAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.install.name());
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
        if let Some(installer) = &self.installer {
            node.push((INSTALLER.name, installer.as_str()));
        }
    }
}
