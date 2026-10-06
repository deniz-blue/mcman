use std::fmt::{self, Display};

use kdl::KdlNode;

use crate::{
    addons::Addon,
    core::{
        kdl::{write_entries, KdlMaybeRead, KdlRead, KdlWrite, Reader},
        relative_path::RelativePath,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageInput {
    Git(GitRequest),
    Addon(Addon),
}

impl KdlMaybeRead for PackageInput {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        if !reader.next_argument_is(GitRequest::TYPE_NAME) {
            return Addon::read_with(reader).map(Self::Addon);
        }

        reader.argument();
        Some(Self::Git(GitRequest::read(reader)))
    }
}

impl KdlWrite for PackageInput {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Git(request) => {
                node.push(GitRequest::TYPE_NAME);
                request.write(node);
            }
            Self::Addon(addon) => addon.write(node),
        }
    }
}

impl Display for PackageInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GitRequest {
    pub url: String,
    pub path: RelativePath,
    pub rev: Option<String>,
}

impl GitRequest {
    pub const TYPE_NAME: &'static str = "git";
}

impl KdlRead for GitRequest {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument("repository url"),
            path: reader.parsed_property("path").unwrap_or_default(),
            rev: reader.property("rev"),
        }
    }
}

impl KdlWrite for GitRequest {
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
