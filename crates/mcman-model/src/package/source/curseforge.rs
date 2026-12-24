use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlWrite, Reader, ValueKind};

const PROJECT_ID: EntryDescription = EntryDescription::new(
    "curseforge:project",
    ValueKind::Number,
    "the CurseForge project's id",
);
const FILE_ID: EntryDescription = EntryDescription::new(
    "curseforge:file",
    ValueKind::Number,
    "the CurseForge file's id",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurseForgeOrigin {
    pub project_id: u64,
    pub file_id: u64,
}

impl KdlMaybeRead for CurseForgeOrigin {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let project_id = reader.unsigned_property(&PROJECT_ID)?;

        Some(Self {
            project_id,
            file_id: reader.unsigned_property(&FILE_ID)?,
        })
    }
}

impl KdlWrite for CurseForgeOrigin {
    fn write(&self, node: &mut KdlNode) {
        node.push((PROJECT_ID.name, i128::from(self.project_id)));
        node.push((FILE_ID.name, i128::from(self.file_id)));
    }
}
