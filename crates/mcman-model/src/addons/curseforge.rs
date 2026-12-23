use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::CurseForge)),
    "name the project by slug or ID, as in curseforge.com/minecraft/mc-mods/jei",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::CurseForge)),
    "stay on one file, by its file ID. `beta` or `alpha` here lets those in too, `latest` is the same as leaving it out",
).with_default("the newest release for your Minecraft and loader");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurseForgeAddon {
    pub project: String,
    pub version: Option<String>,
}

impl KdlVariant for CurseForgeAddon {
    const TYPE_NAME: &'static str = "curseforge";
    const MEANING: &'static str =
        "adds a project from CurseForge";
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
