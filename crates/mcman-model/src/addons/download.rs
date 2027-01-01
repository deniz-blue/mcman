use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{
    push_property, EntryDescription, KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind,
};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use url::Url;

use super::filename::read_filename;

const URL: EntryDescription = EntryDescription::new("url", ValueKind::Url, "File URL");
const FILENAME: EntryDescription =
    EntryDescription::new("filename", ValueKind::Text, "Output file name")
        .with_default("File name from URL");
const SIZE: EntryDescription =
    EntryDescription::new("size", ValueKind::Number, "Expected size in bytes");

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DownloadAddon {
    pub url: String,
    pub path: RelativePath,
    #[serde(flatten)]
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
        let path = url.split(['?', '#']).next().unwrap_or(url);
        let escaped_name = path.rsplit('/').next().unwrap_or_default();
        let name = percent_decode_str(escaped_name).decode_utf8().ok()?;
        let name = RelativePath::parse(&name).ok()?;
        let is_file_name = !name.is_root() && name.without_parent() == name;

        is_file_name.then_some(name)
    }

    pub fn checksum(&self, algorithm: ChecksumAlgorithm) -> Option<&str> {
        self.checksums.as_ref()?.get(algorithm)
    }

    pub fn is_same_file_as(&self, other: &Self) -> bool {
        let mut shared = self
            .checksums
            .iter()
            .flat_map(Checksums::iter)
            .filter_map(|(algorithm, digest)| {
                Some(digest.eq_ignore_ascii_case(other.checksum(algorithm)?))
            })
            .peekable();

        match shared.peek() {
            Some(_) => shared.all(|matches| matches),
            None => self.url == other.url,
        }
    }
}

impl KdlVariant for DownloadAddon {
    const TYPE_NAME: &'static str = "download";
    const MEANING: &'static str = "Download from URL";
}

impl KdlRead for DownloadAddon {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument(&URL);
        let path = read_filename(reader, &FILENAME).or_else(|| Self::file_name_of(&url));
        if path.is_none() {
            reader.reject("`download` needs a `filename` when its url has no file name".to_owned());
        }

        Self {
            url,
            path: path.unwrap_or_default(),
            checksums: Checksums::read_with(reader),
            size: reader.unsigned_property(&SIZE),
        }
    }
}

impl KdlWrite for DownloadAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        if Self::file_name_of(&self.url).as_ref() != Some(&self.path) {
            node.push((FILENAME.name, self.path.to_string()));
        }
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
        push_property(node, &SIZE, self.size.map(i128::from));
    }
}
