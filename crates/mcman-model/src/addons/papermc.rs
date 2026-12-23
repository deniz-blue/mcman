use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::PaperMc)),
    "pick `paper`, `folia`, `velocity` or `waterfall`",
);
const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::PaperMc)),
    "pick the version of Paper, Folia, Velocity or Waterfall",
)
.with_default("your Minecraft version, or the newest Velocity");
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonBuild(AddonKind::PaperMc)),
    "stay on one build",
)
.with_default("the newest stable build");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperMcAddon {
    pub project: String,
    pub version: Option<String>,
    pub build: Option<String>,
}

impl KdlVariant for PaperMcAddon {
    const TYPE_NAME: &'static str = "papermc";
    const MEANING: &'static str = "adds a server or proxy jar from PaperMC";
}

impl KdlRead for PaperMcAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            project: reader.required_argument_or_property(&PROJECT),
            version: reader.property(&VERSION),
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for PaperMcAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.project.as_str());
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
