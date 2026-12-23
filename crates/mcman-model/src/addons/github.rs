use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const REPOSITORY: EntryDescription = EntryDescription::new(
    "repository",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::GitHub)),
    "GitHub repository as `owner/name`",
);
pub(super) const TAG: EntryDescription = EntryDescription::new(
    "tag",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::GitHub)),
    "Release tag",
)
.with_default("Latest release");
const ASSET: EntryDescription = EntryDescription::new(
    "asset",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::GitHub)),
    "File name, `*` matches anything. Required if the release has multiple files.",
)
.with_default("Only file in the release");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHubAddon {
    pub repository: String,
    pub tag: Option<String>,
    pub asset: Option<String>,
}

impl KdlVariant for GitHubAddon {
    const TYPE_NAME: &'static str = "github";
    const MEANING: &'static str = "GitHub release files";
}

impl KdlRead for GitHubAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            repository: reader.required_argument_or_property(&REPOSITORY),
            tag: reader.property(&TAG),
            asset: reader.property(&ASSET),
        }
    }
}

impl KdlWrite for GitHubAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.repository.as_str());
        if let Some(tag) = &self.tag {
            node.push((TAG.name, tag.as_str()));
        }
        if let Some(asset) = &self.asset {
            node.push((ASSET.name, asset.as_str()));
        }
    }
}
