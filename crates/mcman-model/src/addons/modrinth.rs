use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::version_request::VersionRequest;

use crate::addons::AddonKind;
use crate::value::ModelValue;

pub fn looks_like_version_id(pin: &str) -> bool {
    pin.len() == 8
        && pin.chars().all(|c| c.is_ascii_alphanumeric())
        && pin.chars().any(|c| c.is_ascii_alphabetic())
}

const ID: EntryDescription = EntryDescription::new(
    "id",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Modrinth)),
    "Modrinth project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Modrinth)),
    "Version name or ID. Can be missing (`latest`) or `beta` to use latest version.",
)
.with_default("Latest version");
const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::ModLoader),
    "Override platform filtering",
)
.with_default("auto");
const FILES: EntryDescription = EntryDescription::new(
    "files",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Modrinth)),
    "Override picked file",
)
.with_default("default");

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
    const MEANING: &'static str = "A Modrinth project";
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
