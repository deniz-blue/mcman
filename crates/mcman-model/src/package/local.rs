use std::path::PathBuf;

use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{
    push_child, push_children, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LocalFiles {
    pub folder: PathBuf,
    pub files: Vec<LocalFile>,
}

impl LocalFiles {
    pub const FOLDER_NODE: &'static str = "folder";

    pub(crate) fn read_children(children: &[&KdlNode], errors: &mut Errors) -> Self {
        let mut local = Self::default();

        for child in children {
            match child.name().value() {
                Self::FOLDER_NODE => {
                    let mut reader = Reader::new(child, errors);
                    local.folder = PathBuf::from(reader.required_argument("folder path"));
                    reader.reject_unread();
                }
                LocalFile::NODE_NAME => local.files.push(LocalFile::read_node(child, errors)),
                _ => errors.push(
                    child.span(),
                    "a package with `file` takes nothing but `folder` and `file`",
                ),
            }
        }

        local
    }

    pub(crate) fn write(&self, node: &mut KdlNode) {
        if !self.folder.as_os_str().is_empty() {
            let mut folder = KdlNode::new(Self::FOLDER_NODE);
            folder.push(self.folder.to_string_lossy().as_ref());
            push_child(node, folder);
        }

        push_children(node, LocalFile::NODE_NAME, &self.files);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile {
    pub from: PathBuf,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub executable: bool,
}

impl KdlNamedNode for LocalFile {
    const NODE_NAME: &'static str = "file";
}

impl KdlRead for LocalFile {
    fn read(reader: &mut Reader) -> Self {
        let from: String = reader.required_argument("source path");
        let path = match reader.parsed_property("path") {
            Some(path) => path,
            None => RelativePath::parse(&from).unwrap_or_else(|_| {
                reader.reject(format!("`{from}` needs a `path` to be written to"));
                RelativePath::root()
            }),
        };
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `file` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });

        Self {
            from: PathBuf::from(from),
            path,
            checksums,
            executable: reader.flag_property("executable"),
        }
    }
}

impl KdlWrite for LocalFile {
    fn write(&self, node: &mut KdlNode) {
        let from = self.from.to_string_lossy();
        let path = self.path.to_string();

        node.push(from.as_ref());
        if path != from {
            node.push(("path", path));
        }
        self.checksums.write(node);
        if self.executable {
            node.push(("executable", true));
        }
    }
}
