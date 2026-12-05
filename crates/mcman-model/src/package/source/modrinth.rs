use kdl::KdlNode;
use mcman_kdl::{KdlMaybeRead, KdlWrite, Reader};

const PROJECT_ID: &str = "modrinth:project";
const PROJECT_SLUG: &str = "modrinth:slug";
const PROJECT_TITLE: &str = "modrinth:title";
const VERSION_ID: &str = "modrinth:version";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModrinthOrigin {
    pub project_id: String,
    pub project_slug: String,
    pub project_title: String,
    pub version_id: String,
}

impl KdlMaybeRead for ModrinthOrigin {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let project_id = reader.property(PROJECT_ID)?;

        Some(Self {
            project_id,
            project_slug: reader.required_property(PROJECT_SLUG),
            project_title: reader.required_property(PROJECT_TITLE),
            version_id: reader.required_property(VERSION_ID),
        })
    }
}

impl KdlWrite for ModrinthOrigin {
    fn write(&self, node: &mut KdlNode) {
        node.push((PROJECT_ID, self.project_id.as_str()));
        node.push((PROJECT_SLUG, self.project_slug.as_str()));
        node.push((PROJECT_TITLE, self.project_title.as_str()));
        node.push((VERSION_ID, self.version_id.as_str()));
    }
}
