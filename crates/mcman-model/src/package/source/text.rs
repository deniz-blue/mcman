use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};

const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "where the file is written");
const CONTENTS: EntryDescription =
    EntryDescription::new("contents", ValueKind::Text, "what the file holds");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextInput {
    pub path: RelativePath,
    pub contents: String,
}

impl KdlNamedNode for TextInput {
    const NODE_NAME: &'static str = "text";
    const MEANING: &'static str = "a file written out from the text kept here";
}

impl KdlRead for TextInput {
    fn read(reader: &mut Reader) -> Self {
        Self {
            path: reader.required_parsed_argument(&PATH).unwrap_or_default(),
            contents: reader.required_argument(&CONTENTS),
        }
    }
}

impl KdlWrite for TextInput {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.path.to_string());
        node.push(self.contents.as_str());
    }
}
