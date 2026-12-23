use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::version_request::VersionRequest;

use crate::addons::AddonKind;
use crate::value::ModelValue;

const ID: EntryDescription = EntryDescription::new(
    "id",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Modrinth)),
    "name the project, as in modrinth.com/mod/sodium",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Modrinth)),
    "stay on one version, copied from Modrinth. `beta` or `alpha` here lets those in too, `latest` is the same as leaving it out",
).with_default("the newest release for your Minecraft and loader");
const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::ModLoader),
    "get the file made for another loader: `minecraft` for a resource pack, `iris` for a shader, `fabric` on a NeoForge server",
).with_default("your loader");
const FILES: EntryDescription = EntryDescription::new(
    "files",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Modrinth)),
    "pick files by name, when a version has several",
)
.with_default("the main file");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModrinthAddon {
    pub id: String,
    pub version: Option<String>,
    pub loader: Option<String>,
    pub files: Vec<String>,
}

impl ModrinthAddon {
    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version.as_deref())
    }
}

impl KdlVariant for ModrinthAddon {
    const TYPE_NAME: &'static str = "modrinth";
    const MEANING: &'static str = "adds a project from Modrinth";
}

impl KdlRead for ModrinthAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            id: reader.required_argument_or_property(&ID),
            version: reader.property(&VERSION),
            loader: reader.property(&LOADER),
            files: reader.list_property(&FILES),
        }
    }
}

impl KdlWrite for ModrinthAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.id.as_str());
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
        if !self.files.is_empty() {
            node.push((FILES.name, self.files.join(" ")));
        }
    }
}
