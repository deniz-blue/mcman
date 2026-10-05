use std::path::{Path, PathBuf};

use kdl::KdlNode;
use miette::Diagnostic;
use thiserror::Error;

use crate::core::{
    fs::{read_text_if_exists, write_atomically, FsError},
    kdl::{
        push_child, push_children, reject_node, Errors, KdlParseError, KdlRead, KdlWrite, Reader,
    },
    relative_path::RelativePath,
};

mod entry;
mod package;
mod placed;
mod platform;
mod target;

pub use entry::{Locked, LockedAddon, LockedInclude};
pub use package::DeclaredPackage;
pub use placed::PlacedTarget;
pub use platform::LockedPlatform;
pub use target::{LockedTarget, PackageEntry};

pub const LOCKFILE_VERSION: u64 = 1;

const LOCKFILE_NAME: &str = "mcman.lock";
const LOCKFILE_NODES: &str = "lock, target, placed";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lockfile {
    pub header: LockfileHeader,
    pub targets: Vec<LockedTarget>,
    pub placed: Vec<PlacedTarget>,
}

impl Lockfile {
    pub fn with_targets(self, targets: Vec<LockedTarget>) -> Lockfile {
        let header = if targets == self.targets {
            self.header
        } else {
            LockfileHeader {
                version: LOCKFILE_VERSION,
                generated: jiff::Timestamp::now().to_string(),
            }
        };

        Lockfile {
            header,
            targets,
            placed: self.placed,
        }
    }

    pub fn target(&self, name: &str) -> Option<&LockedTarget> {
        self.targets.iter().find(|target| target.name == name)
    }

    pub fn placed(&self, target: &str) -> Option<&PlacedTarget> {
        self.placed.iter().find(|placed| placed.name == target)
    }

    pub fn set_placed(&mut self, placed: PlacedTarget) {
        match self.placed.iter_mut().find(|held| held.name == placed.name) {
            Some(held) => *held = placed,
            None => self.placed.push(placed),
        }
    }

    pub fn remove_placed(&mut self, target: &str) {
        self.placed.retain(|placed| placed.name != target);
    }
}

impl KdlRead for Lockfile {
    fn read(reader: &mut Reader) -> Self {
        let mut lockfile = Self::default();

        for node in reader.children() {
            let errors = reader.errors();

            match node.name().value() {
                "lock" => lockfile.header = LockfileHeader::read_node(node, errors),
                "target" => lockfile.targets.push(LockedTarget::read(node, errors)),
                "placed" => lockfile.placed.push(PlacedTarget::read(node, errors)),
                _ => reject_node(node, errors, LOCKFILE_NODES),
            }
        }

        lockfile
    }
}

impl KdlWrite for Lockfile {
    fn write(&self, node: &mut KdlNode) {
        push_child(node, self.header.to_kdl("lock"));
        push_children(node, "target", &self.targets);
        push_children(node, "placed", &self.placed);
    }
}

fn lockfile_path(manifest: &Path) -> PathBuf {
    manifest.with_file_name(LOCKFILE_NAME)
}

#[derive(Debug, Error, Diagnostic)]
pub enum LockfileError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Read(#[from] FsError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Parse(#[from] KdlParseError),
}

pub async fn load_lockfile(manifest: &Path) -> Result<Lockfile, LockfileError> {
    let path = lockfile_path(manifest);

    match read_text_if_exists(&path).await? {
        Some(text) => Ok(Lockfile::parse_from_str(&path.to_string_lossy(), &text)?),
        None => Ok(Lockfile::default()),
    }
}

pub async fn write_lockfile(manifest: &Path, lockfile: &Lockfile) -> Result<(), FsError> {
    write_atomically(&lockfile_path(manifest), lockfile.to_kdl_str().as_bytes()).await
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockfileHeader {
    pub version: u64,
    pub generated: String,
}

impl KdlRead for LockfileHeader {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.unsigned_property("version").unwrap_or_default(),
            generated: reader.required_property("generated"),
        }
    }
}

impl KdlWrite for LockfileHeader {
    fn write(&self, node: &mut KdlNode) {
        node.push(("version", i128::from(self.version)));
        node.push(("generated", self.generated.as_str()));
    }
}

fn push_directory(node: &mut KdlNode, directory: &RelativePath) {
    if !directory.is_root() {
        let mut child = KdlNode::new("dir");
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
