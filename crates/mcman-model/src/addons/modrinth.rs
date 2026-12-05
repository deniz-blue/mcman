use kdl::KdlNode;
use mcman_kdl::{KdlRead, KdlVariant, KdlWrite, Reader};

use crate::satisfies::LATEST;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModrinthAddon {
    pub id: String,
    pub version: Option<String>,
    pub loader: Option<String>,
    pub files: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModrinthVersionRequest<'a> {
    Release,
    Beta,
    Alpha,
    Exact(&'a str),
}

impl ModrinthAddon {
    pub fn version_request(&self) -> ModrinthVersionRequest<'_> {
        match self.version.as_deref() {
            None | Some(LATEST) => ModrinthVersionRequest::Release,
            Some("beta") => ModrinthVersionRequest::Beta,
            Some("alpha") => ModrinthVersionRequest::Alpha,
            Some(version) => ModrinthVersionRequest::Exact(version),
        }
    }
}

impl KdlVariant for ModrinthAddon {
    const TYPE_NAME: &'static str = "modrinth";
}

impl KdlRead for ModrinthAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            id: reader.required_argument_or_property("id"),
            version: reader.property("version"),
            loader: reader.property("loader"),
            files: reader.list_property("files"),
        }
    }
}

impl KdlWrite for ModrinthAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.id.as_str());
        if let Some(version) = &self.version {
            node.push(("version", version.as_str()));
        }
        if let Some(loader) = &self.loader {
            node.push(("loader", loader.as_str()));
        }
        if !self.files.is_empty() {
            node.push(("files", self.files.join(" ")));
        }
    }
}
