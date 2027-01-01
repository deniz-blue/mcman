use kdl::KdlNode;
use mcman_kdl::{
    push_property, EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind,
};

use crate::addons::install::{InstallKind, INSTALL};
use crate::platform::PlatformKind;
use crate::satisfies::{exact_version, is_none_or_eq, Satisfies};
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

impl Satisfies for FabricAddon {
    fn satisfies(&self, request: &Self) -> bool {
        let Self {
            install,
            loader,
            installer,
        } = request;

        self.install == *install
            && is_none_or_eq(exact_version(loader.as_deref()), self.loader.as_deref())
            && is_none_or_eq(
                exact_version(installer.as_deref()),
                self.installer.as_deref(),
            )
    }
}

impl KdlWrite for FabricAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.install.name());
        push_property(node, &LOADER, self.loader.as_deref());
        push_property(node, &INSTALLER, self.installer.as_deref());
    }
}
