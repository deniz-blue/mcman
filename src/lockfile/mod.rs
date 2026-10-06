use std::path::{Path, PathBuf};

use kdl::KdlNode;

use crate::core::{
    fs::{write_atomically, FsError},
    kdl::{
        push_child, push_children, read_kdl_file_or_default, reject_node, Errors, KdlFileError,
        KdlNamedNode, KdlRead, KdlWrite, Reader,
    },
    relative_path::RelativePath,
};

mod entry;
mod package;
mod target;

pub use entry::{Locked, LockedAddon, LockedInclude};
pub use package::DeclaredPackage;
pub use target::{LockedTarget, PackageEntry};

pub const LOCKFILE_VERSION: u64 = 2;

const LOCKFILE_NAME: &str = "mcman.lock";
const LOCKFILE_NODES: &[&str] = &[LockfileHeader::NODE_NAME, LockedTarget::NODE_NAME];
const DIRECTORY_NODE: &str = "dir";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lockfile {
    pub header: LockfileHeader,
    pub targets: Vec<LockedTarget>,
}

impl Lockfile {
    pub fn with_targets(self, targets: Vec<LockedTarget>) -> Lockfile {
        let header = if targets == self.targets {
            self.header
        } else {
            LockfileHeader {
                version: LOCKFILE_VERSION,
                generated: jiff::Timestamp::now(),
            }
        };

        Lockfile { header, targets }
    }

    pub fn target(&self, name: &str) -> Option<&LockedTarget> {
        self.targets.iter().find(|target| target.name == name)
    }
}

impl KdlRead for Lockfile {
    fn read(reader: &mut Reader) -> Self {
        let children = reader.children();
        let Some(header) = reader.required_child(LockfileHeader::NODE_NAME) else {
            return Self::default();
        };
        let errors = reader.errors();
        let header_span = header.span();
        let header = LockfileHeader::read_node(header, errors);

        if header.version > LOCKFILE_VERSION {
            errors.push(
                header_span,
                format!(
                    "this lockfile is version {}, but this mcman reads up to version {LOCKFILE_VERSION}",
                    header.version
                ),
            );
            return Self::default();
        }

        let mut lockfile = Self {
            header,
            ..Self::default()
        };

        for node in children {
            match node.name().value() {
                LockfileHeader::NODE_NAME => {}
                LockedTarget::NODE_NAME => lockfile.targets.push(LockedTarget::read(node, errors)),
                _ => reject_node(node, errors, LOCKFILE_NODES),
            }
        }

        lockfile
    }
}

impl KdlWrite for Lockfile {
    fn write(&self, node: &mut KdlNode) {
        push_child(node, self.header.to_named_kdl());
        push_children(node, LockedTarget::NODE_NAME, &self.targets);
    }
}

fn lockfile_path(manifest: &Path) -> PathBuf {
    manifest.with_file_name(LOCKFILE_NAME)
}

pub async fn load_lockfile(manifest: &Path) -> Result<Lockfile, KdlFileError> {
    read_kdl_file_or_default(&lockfile_path(manifest)).await
}

pub async fn write_lockfile(manifest: &Path, lockfile: &Lockfile) -> Result<(), FsError> {
    write_atomically(&lockfile_path(manifest), lockfile.to_kdl_str().as_bytes()).await
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockfileHeader {
    pub version: u64,
    pub generated: jiff::Timestamp,
}

impl KdlNamedNode for LockfileHeader {
    const NODE_NAME: &'static str = "lock";
}

impl KdlRead for LockfileHeader {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.unsigned_property("version").unwrap_or_default(),
            generated: reader
                .required_parsed_property("generated")
                .unwrap_or_default(),
        }
    }
}

impl KdlWrite for LockfileHeader {
    fn write(&self, node: &mut KdlNode) {
        node.push(("version", i128::from(self.version)));
        node.push(("generated", self.generated.to_string()));
    }
}

fn push_directory(node: &mut KdlNode, directory: &RelativePath) {
    if !directory.is_root() {
        let mut child = KdlNode::new(DIRECTORY_NODE);
        child.push(directory.to_string());
        push_child(node, child);
    }
}

fn read_directory(node: &KdlNode, errors: &mut Errors) -> RelativePath {
    let mut reader = Reader::new(node, errors);
    let directory = reader
        .required_parsed_argument("directory path")
        .unwrap_or_default();
    reader.reject_unread();

    directory
}
