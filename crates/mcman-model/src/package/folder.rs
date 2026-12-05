use std::path::PathBuf;

use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{
    push_child, push_children, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader,
};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PinnedFolder {
    pub location: String,
    pub files: Vec<PinnedFile>,
}

impl PinnedFolder {
    pub const FOLDER_NODE: &'static str = "folder";

    pub(crate) fn read_folder(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let folder = reader.required_argument("folder path");
        reader.reject_unread();

        Self {
            location: folder,
            files: Vec::new(),
        }
    }

    pub fn location_of(&self, file: &PinnedFile) -> String {
        let from = file.path_in_folder.to_string_lossy();

        if self.location.is_empty() {
            from.into_owned()
        } else {
            format!("{}/{from}", self.location.trim_end_matches('/'))
        }
    }

    pub(crate) fn write(&self, node: &mut KdlNode, follows_a_folder: bool) {
        if !self.location.is_empty() || follows_a_folder {
            let mut folder = KdlNode::new(Self::FOLDER_NODE);
            folder.push(if self.location.is_empty() {
                "."
            } else {
                self.location.as_str()
            });
            push_child(node, folder);
        }

        push_children(node, PinnedFile::NODE_NAME, &self.files);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedFile {
    pub path_in_folder: PathBuf,
    pub destination: RelativePath,
    pub checksums: Checksums,
    pub executable: bool,
    pub url: Option<Url>,
}

impl KdlNamedNode for PinnedFile {
    const NODE_NAME: &'static str = "file";
}

impl KdlRead for PinnedFile {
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
            path_in_folder: PathBuf::from(from),
            destination: path,
            checksums,
            executable: reader.flag_property("executable"),
            url: reader.parsed_property("url"),
        }
    }
}

impl KdlWrite for PinnedFile {
    fn write(&self, node: &mut KdlNode) {
        let from = self.path_in_folder.to_string_lossy();
        let path = self.destination.to_string();

        node.push(from.as_ref());
        if path != from {
            node.push(("path", path));
        }
        self.checksums.write(node);
        if self.executable {
            node.push(("executable", true));
        }
        if let Some(url) = &self.url {
            node.push(("url", url.as_str()));
        }
    }
}
