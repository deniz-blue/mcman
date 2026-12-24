use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlWrite, Reader, ValueKind};

const PROJECT_ID: EntryDescription = EntryDescription::new(
    "modrinth:project",
    ValueKind::Text,
    "the Modrinth project's id",
);
const PROJECT_SLUG: EntryDescription =
    EntryDescription::new("modrinth:slug", ValueKind::Text, "the project's slug");
const PROJECT_TITLE: EntryDescription =
    EntryDescription::new("modrinth:title", ValueKind::Text, "the project's title");
const VERSION_ID: EntryDescription =
    EntryDescription::new("modrinth:version", ValueKind::Text, "the version's id");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModrinthOrigin {
    pub project_id: String,
    pub project_slug: Option<String>,
    pub project_title: String,
    pub version_id: String,
}

impl KdlMaybeRead for ModrinthOrigin {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let project_id = reader.property(&PROJECT_ID)?;

        Some(Self {
            project_id,
            project_slug: reader.property(&PROJECT_SLUG),
            project_title: reader.required_property(&PROJECT_TITLE),
            version_id: reader.required_property(&VERSION_ID),
        })
    }
}

impl KdlWrite for ModrinthOrigin {
    fn write(&self, node: &mut KdlNode) {
        node.push((PROJECT_ID.name, self.project_id.as_str()));
        if let Some(slug) = &self.project_slug {
            node.push((PROJECT_SLUG.name, slug.as_str()));
        }
        node.push((PROJECT_TITLE.name, self.project_title.as_str()));
        node.push((VERSION_ID.name, self.version_id.as_str()));
    }
}
