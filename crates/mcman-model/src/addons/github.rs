use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const REPOSITORY: EntryDescription = EntryDescription::new(
    "repository",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::GitHub)),
    "owner/repository",
);
pub(super) const TAG: EntryDescription = EntryDescription::new(
    "tag",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::GitHub)),
    "the release tag; the latest release if left out",
);
const ASSET: EntryDescription = EntryDescription::new(
    "asset",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::GitHub)),
    "a file name pattern, needed when a release has more than one file",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHubAddon {
    pub repository: String,
    pub tag: Option<String>,
    pub asset: Option<String>,
}

impl KdlVariant for GitHubAddon {
    const TYPE_NAME: &'static str = "github";
    const MEANING: &'static str = "a file from a release of a public GitHub repository";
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
