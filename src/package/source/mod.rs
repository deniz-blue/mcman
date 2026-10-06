use kdl::KdlNode;

use crate::{
    core::kdl::{Errors, KdlNamedNode, KdlRead, KdlWrite},
    package::source::{download::Download, git::Git},
};

pub mod download;
pub mod git;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageSource {
    Download(Download),
    Git(Git),
}

impl PackageSource {
    pub(crate) fn read(node: &KdlNode, errors: &mut Errors) -> Option<Self> {
        match node.name().value() {
            Git::NODE_NAME => Some(Self::Git(Git::read_node(node, errors))),
            Download::NODE_NAME => Some(Self::Download(Download::read_node(node, errors))),
            _ => None,
        }
    }

    pub(crate) fn node_name(&self) -> &'static str {
        match self {
            Self::Download(_) => Download::NODE_NAME,
            Self::Git(_) => Git::NODE_NAME,
        }
    }
}

impl KdlWrite for PackageSource {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Download(download) => download.write(node),
            Self::Git(git) => git.write(node),
        }
    }
}
