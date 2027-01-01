use kdl::KdlNode;
use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_kdl::{
    push_property, EntryDescription, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind,
};
use url::Url;

use crate::{
    package::source::download::{file_name_in_url, read_download_path, write_download_path},
    satisfies::{is_none_or_eq, Satisfies},
};

const URL: EntryDescription = EntryDescription::new("url", ValueKind::Url, "File URL");
const SIZE: EntryDescription =
    EntryDescription::new("size", ValueKind::Number, "Expected size in bytes");

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DownloadAddon {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Option<Checksums>,
    pub size: Option<u64>,
}

impl DownloadAddon {
    pub fn at(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let is_a_file = matches!(url.scheme(), "http" | "https") && url.path() != "/";

        Some(Self {
            path: Self::file_name_of(address).filter(|_| is_a_file)?,
            url: address.to_owned(),
            checksums: None,
            size: None,
        })
    }

    pub fn file_name_of(url: &str) -> Option<RelativePath> {
        file_name_in_url(url)
    }
}

impl KdlVariant for DownloadAddon {
    const TYPE_NAME: &'static str = "download";
    const MEANING: &'static str = "Download from URL";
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

impl Satisfies for DownloadAddon {
    fn satisfies(&self, request: &Self) -> bool {
        let Self {
            url,
            path,
            checksums,
            size,
        } = request;

        self.url == *url
            && self.path == *path
            && is_none_or_eq(checksums.as_ref(), self.checksums.as_ref())
            && is_none_or_eq(size.as_ref(), self.size.as_ref())
    }
}

impl KdlWrite for DownloadAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
        push_property(node, &SIZE, self.size.map(i128::from));
    }
}
