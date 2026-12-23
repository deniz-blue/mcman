use std::path::PathBuf;

use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{
    push_child, push_children, EntryDescription, Errors, KdlMaybeRead, KdlNamedNode, KdlRead,
    KdlWrite, Reader, ValueKind,
};
use url::Url;

const FOLDER: EntryDescription =
    EntryDescription::new("folder path", ValueKind::Text, "the folder");
const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Text,
    "the file, inside the folder",
);
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "where it is written");
const EXECUTABLE: EntryDescription = EntryDescription::new(
    "executable",
    ValueKind::Boolean,
    "whether the file can be run",
);
const URL: EntryDescription = EntryDescription::new(
    "url",
    ValueKind::Url,
    "where the same file can be downloaded",
);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PinnedFolder {
    pub location: String,
    pub files: Vec<PinnedFile>,
}

impl KdlNamedNode for PinnedFolder {
    const NODE_NAME: &'static str = "folder";
    const MEANING: &'static str = "the local folder the files below it come from";
}

impl PinnedFolder {
    pub(crate) fn read_folder(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let folder = reader.required_argument(&FOLDER);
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
            let mut folder = KdlNode::new(Self::NODE_NAME);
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
    const MEANING: &'static str = "a file of a local folder, as locked";
}

impl KdlRead for PinnedFile {
    fn read(reader: &mut Reader) -> Self {
        let from: String = reader.required_argument(&SOURCE);
        let path = match reader.parsed_property(&PATH) {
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
            executable: reader.flag_property(&EXECUTABLE),
            url: reader.parsed_property(&URL),
        }
    }
}

impl KdlWrite for PinnedFile {
    fn write(&self, node: &mut KdlNode) {
        let from = self.path_in_folder.to_string_lossy();
        let path = self.destination.to_string();

        node.push(from.as_ref());
        if path != from {
            node.push((PATH.name, path));
        }
        self.checksums.write(node);
        if self.executable {
            node.push((EXECUTABLE.name, true));
        }
        if let Some(url) = &self.url {
            node.push((URL.name, url.as_str()));
        }
    }
}
