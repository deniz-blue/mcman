use kdl::KdlNode;
use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_kdl::{EntryDescription, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::package::source::download::{file_name_in_url, read_download_path, write_download_path};

const URL: EntryDescription =
    EntryDescription::new("url", ValueKind::Url, "give the file's address");
const SIZE: EntryDescription = EntryDescription::new(
    "size",
    ValueKind::Number,
    "check the file is this many bytes",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadAddon {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Option<Checksums>,
    pub size: Option<u64>,
}

impl DownloadAddon {
    pub fn file_name_of(url: &str) -> Option<RelativePath> {
        file_name_in_url(url)
    }
}

impl KdlVariant for DownloadAddon {
    const TYPE_NAME: &'static str = "download";
    const MEANING: &'static str = "adds a file from a URL";
}

impl KdlRead for DownloadAddon {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument(&URL);
        let path = read_download_path(reader, &url);

        Self {
            url,
            path,
            checksums: Checksums::read_with(reader),
            size: reader.unsigned_property(&SIZE),
        }
    }
}

impl KdlWrite for DownloadAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
        if let Some(size) = self.size {
            node.push((SIZE.name, i128::from(size)));
        }
    }
}
