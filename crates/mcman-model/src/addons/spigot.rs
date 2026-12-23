use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Minecraft)),
    "build another Minecraft version",
)
.with_default("your Minecraft version");
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Spigot)),
    "use one BuildTools build",
)
.with_default("the one for that version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpigotAddon {
    pub version: Option<String>,
    pub build: Option<String>,
}

impl KdlVariant for SpigotAddon {
    const TYPE_NAME: &'static str = "spigot";
    const MEANING: &'static str = "builds a Spigot server jar with BuildTools and adds it";
}

impl KdlRead for SpigotAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for SpigotAddon {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
