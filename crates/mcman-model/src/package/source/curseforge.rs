use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlWrite, Reader, ValueKind};

const PROJECT_ID: EntryDescription = EntryDescription::new(
    "curseforge:project",
    ValueKind::Number,
    "the CurseForge project's id",
);
const PROJECT_TITLE: EntryDescription =
    EntryDescription::new("curseforge:title", ValueKind::Text, "the project's title");
const FILE_ID: EntryDescription = EntryDescription::new(
    "curseforge:file",
    ValueKind::Number,
    "the CurseForge file's id",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurseForgeOrigin {
    pub project_id: u64,
    pub project_title: Option<String>,
    pub file_id: u64,
}

impl KdlMaybeRead for CurseForgeOrigin {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let project_id = reader.unsigned_property(&PROJECT_ID)?;

        Some(Self {
            project_id,
            project_title: reader.property(&PROJECT_TITLE),
            file_id: reader.unsigned_property(&FILE_ID)?,
        })
    }
}

impl KdlWrite for CurseForgeOrigin {
    fn write(&self, node: &mut KdlNode) {
        node.push((PROJECT_ID.name, i128::from(self.project_id)));
        node.push((FILE_ID.name, i128::from(self.file_id)));
        if let Some(title) = &self.project_title {
            node.push((PROJECT_TITLE.name, title.as_str()));
        }
    }
}
