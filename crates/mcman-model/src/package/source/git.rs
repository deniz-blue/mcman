use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};

const URL: EntryDescription =
    EntryDescription::new("repository url", ValueKind::Url, "the repository's address");
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "the folder to check it out into");
const COMMIT: EntryDescription =
    EntryDescription::new("commit", ValueKind::Text, "the commit that is locked");

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Git {
    pub url: String,
    pub path: RelativePath,
    pub commit: String,
}

impl KdlNamedNode for Git {
    const NODE_NAME: &'static str = "git";
    const MEANING: &'static str = "a repository to check out";
}

impl KdlRead for Git {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument(&URL),
            path: reader.parsed_property(&PATH).unwrap_or_default(),
            commit: reader.required_property(&COMMIT),
        }
    }
}

impl KdlWrite for Git {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if !self.path.is_root() {
            node.push((PATH.name, self.path.to_string()));
        }
        node.push((COMMIT.name, self.commit.as_str()));
    }
}
