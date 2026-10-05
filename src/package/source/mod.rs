use kdl::KdlNode;

use crate::{
    core::kdl::{Errors, KdlRead, KdlWrite},
    package::source::{download::Download, git::Git},
    store::ObjectFile,
};

pub mod download;
pub mod git;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageSource {
    Download(Download),
    Git(Git),
    Object(ObjectFile),
}

impl PackageSource {
    pub(crate) fn read(node: &KdlNode, errors: &mut Errors) -> Option<Self> {
        match node.name().value() {
            "git" => Some(Self::Git(Git::read_node(node, errors))),
            _ => PackageFile::read(node, errors).map(Self::from),
        }
    }

    pub(crate) fn node_name(&self) -> &'static str {
        match self {
            Self::Download(_) => "download",
            Self::Git(_) => "git",
            Self::Object(_) => "object",
        }
    }
}

impl KdlWrite for PackageSource {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Download(download) => download.write(node),
            Self::Git(git) => git.write(node),
            Self::Object(file) => file.write(node),
        }
    }
}

impl From<PackageFile> for PackageSource {
    fn from(file: PackageFile) -> Self {
        match file {
            PackageFile::Download(download) => Self::Download(download),
            PackageFile::Object(file) => Self::Object(file),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageFile {
    Download(Download),
    Object(ObjectFile),
}

impl PackageFile {
    pub(crate) fn read(node: &KdlNode, errors: &mut Errors) -> Option<Self> {
        match node.name().value() {
            "download" => Some(Self::Download(Download::read_node(node, errors))),
            "object" => Some(Self::Object(ObjectFile::read_node(node, errors))),
            _ => None,
        }
    }

    pub(crate) fn node_name(&self) -> &'static str {
        match self {
            Self::Download(_) => "download",
            Self::Object(_) => "object",
        }
    }
}

impl KdlWrite for PackageFile {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Download(download) => download.write(node),
            Self::Object(file) => file.write(node),
        }
    }
}
