use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Hangar)),
    "name the plugin, as in hangar.papermc.io/ViaVersion/ViaVersion",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Hangar)),
    "stay on one version",
)
.with_default("the newest on the Release channel");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HangarAddon {
    pub project: String,
    pub version: Option<String>,
}

impl KdlVariant for HangarAddon {
    const TYPE_NAME: &'static str = "hangar";
    const MEANING: &'static str = "adds a plugin from Hangar";
}

impl KdlRead for HangarAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            project: reader.required_argument_or_property(&PROJECT),
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for HangarAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.project.as_str());
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
