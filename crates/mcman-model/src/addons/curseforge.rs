use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::CurseForge)),
    "CurseForge project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::CurseForge)),
    "File ID. Can be missing (`latest`), `beta` or `alpha` to use latest file.",
)
.with_default("Latest version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurseForgeAddon {
    pub project: String,
    pub version: Option<String>,
}

impl KdlVariant for CurseForgeAddon {
    const TYPE_NAME: &'static str = "curseforge";
    const MEANING: &'static str = "CurseForge project";
}

impl KdlRead for CurseForgeAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            project: reader.required_argument_or_property(&PROJECT),
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for CurseForgeAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.project.as_str());
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
