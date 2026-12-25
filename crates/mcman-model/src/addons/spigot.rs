use kdl::KdlNode;
use mcman_kdl::{id_value, EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const RESOURCE: EntryDescription = EntryDescription::new(
    "resource",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Spigot)),
    "SpigotMC resource ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Spigot)),
    "Version ID",
)
.with_default("Latest version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpigotAddon {
    pub resource: String,
    pub version: Option<String>,
}

impl KdlVariant for SpigotAddon {
    const TYPE_NAME: &'static str = "spigot";
    const MEANING: &'static str = "SpigotMC plugin";
}

impl KdlRead for SpigotAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            resource: reader.required_id_argument_or_property(&RESOURCE),
            version: reader.id_property(&VERSION),
        }
    }
}

impl KdlWrite for SpigotAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(id_value(&self.resource));
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
