use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

const URL: EntryDescription =
    EntryDescription::new("repository url", ValueKind::Url, "Git repository URL");
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "Output folder").with_default("Current folder");
pub(super) const REV: EntryDescription =
    EntryDescription::new("rev", ValueKind::Text, "Branch, tag or commit")
        .with_default("Default branch");

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GitAddon {
    pub url: String,
    pub path: RelativePath,
    pub rev: Option<String>,
}

impl KdlVariant for GitAddon {
    const TYPE_NAME: &'static str = "git";
    const MEANING: &'static str = "Clone git repository";
}

impl KdlRead for GitAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument(&URL),
            path: reader.parsed_property(&PATH).unwrap_or_default(),
            rev: reader.property(&REV),
        }
    }
}

impl KdlWrite for GitAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if !self.path.is_root() {
            node.push((PATH.name, self.path.to_string()));
        }
        if let Some(rev) = &self.rev {
            node.push((REV.name, rev.as_str()));
        }
    }
}
