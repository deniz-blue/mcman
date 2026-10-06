use std::path::{Path, PathBuf};

use kdl::KdlNode;

use crate::{
    core::{
        fs::{create_directory, write_atomically, FsError},
        kdl::{
            push_children, read_kdl_file_or_default, reject_node, Errors, KdlFileError,
            KdlNamedNode, KdlRead, KdlWrite, Reader,
        },
        relative_path::RelativePath,
    },
    store::ObjectFile,
};

const STATE_DIRECTORY: &str = ".mcman";
const INSTALLED_NAME: &str = "installed.kdl";
const FILE_NODE: &str = "file";
const INSTALLED_NODES: &[&str] = &[FILE_NODE];
const INSTALLED_TARGETS_NODES: &[&str] = &[InstalledTarget::NODE_NAME];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct InstalledTargets {
    pub targets: Vec<InstalledTarget>,
}

impl InstalledTargets {
    pub fn get(&self, name: &str) -> Option<&InstalledTarget> {
        self.targets.iter().find(|target| target.name == name)
    }

    pub fn set(&mut self, target: InstalledTarget) {
        match self
            .targets
            .iter_mut()
            .find(|held| held.name == target.name)
        {
            Some(held) => *held = target,
            None => self.targets.push(target),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.targets.retain(|target| target.name != name);
    }
}

impl KdlRead for InstalledTargets {
    fn read(reader: &mut Reader) -> Self {
        let children = reader.children();
        let errors = reader.errors();
        let mut installed = Self::default();

        for node in children {
            match node.name().value() {
                InstalledTarget::NODE_NAME => {
                    installed.targets.push(InstalledTarget::read(node, errors))
                }
                _ => reject_node(node, errors, INSTALLED_TARGETS_NODES),
            }
        }

        installed
    }
}

impl KdlWrite for InstalledTargets {
    fn write(&self, node: &mut KdlNode) {
        push_children(node, InstalledTarget::NODE_NAME, &self.targets);
    }
}

fn installed_path(manifest: &Path) -> PathBuf {
    manifest
        .with_file_name(STATE_DIRECTORY)
        .join(INSTALLED_NAME)
}

pub async fn load_installed(manifest: &Path) -> Result<InstalledTargets, KdlFileError> {
    read_kdl_file_or_default(&installed_path(manifest)).await
}

pub async fn write_installed(manifest: &Path, installed: &InstalledTargets) -> Result<(), FsError> {
    let path = installed_path(manifest);

    if let Some(directory) = path.parent() {
        create_directory(directory).await?;
    }

    write_atomically(&path, installed.to_kdl_str().as_bytes()).await
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct InstalledTarget {
    pub name: String,
    pub root: PathBuf,
    pub files: Vec<ObjectFile>,
}

impl InstalledTarget {
    pub fn paths(&self) -> Vec<RelativePath> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }

    pub fn paths_not_in(&self, other: &InstalledTarget) -> Vec<RelativePath> {
        self.files
            .iter()
            .filter(|file| !other.files.iter().any(|kept| kept.path == file.path))
            .map(|file| file.path.clone())
            .collect()
    }

    fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let name = reader.required_argument("target name");
        let root = PathBuf::from(reader.required_property("path"));
        let children = reader.children();
        reader.reject_unread();

        let mut installed = Self {
            name,
            root,
            files: Vec::new(),
        };

        for child in children {
            match child.name().value() {
                FILE_NODE => installed.files.push(ObjectFile::read_node(child, errors)),
                _ => reject_node(child, errors, INSTALLED_NODES),
            }
        }

        installed
    }
}

impl KdlNamedNode for InstalledTarget {
    const NODE_NAME: &'static str = "installed";
}

impl KdlWrite for InstalledTarget {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        node.push(("path", self.root.display().to_string()));
        push_children(node, FILE_NODE, &self.files);
    }
}
