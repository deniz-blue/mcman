use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::version_request::VersionRequest;

use crate::addons::AddonKind;
use crate::value::ModelValue;

const ID: EntryDescription = EntryDescription::new(
    "id",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Modrinth)),
    "the project's slug or id",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Modrinth)),
    "a version id or number to stay on, or release, beta or alpha to follow a channel; the newest fitting release if left out",
);
const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::ModLoader),
    "take the file made for another loader, such as a Fabric mod on NeoForge or a resource pack",
);
const FILES: EntryDescription = EntryDescription::new(
    "files",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Modrinth)),
    "files of the version to take, by name, separated by spaces; the main file if left out",
);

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
    const MEANING: &'static str = "a project from Modrinth";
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
