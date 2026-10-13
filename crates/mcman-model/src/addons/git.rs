use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlRead, KdlVariant, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GitAddon {
    pub url: String,
    pub path: RelativePath,
    pub rev: Option<String>,
}

impl KdlVariant for GitAddon {
    const TYPE_NAME: &'static str = "git";
}

impl KdlRead for GitAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument("repository url"),
            path: reader.parsed_property("path").unwrap_or_default(),
            rev: reader.property("rev"),
        }
    }
}

impl KdlWrite for GitAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if !self.path.is_root() {
            node.push(("path", self.path.to_string()));
        }
        if let Some(rev) = &self.rev {
            node.push(("rev", rev.as_str()));
        }
    }
}
