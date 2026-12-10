use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader};
use percent_encoding::percent_decode_str;

use crate::package::source::modrinth::ModrinthOrigin;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub size: Option<u64>,
    pub modrinth: Option<ModrinthOrigin>,
}

impl Download {
    pub fn is_same_file_as(&self, other: &Download) -> bool {
        let mut shared = self
            .checksums
            .iter()
            .filter_map(|(algorithm, digest)| {
                Some(digest.eq_ignore_ascii_case(other.checksums.get(algorithm)?))
            })
            .peekable();

        match shared.peek() {
            Some(_) => shared.all(|matches| matches),
            None => self.url == other.url,
        }
    }
}

impl KdlNamedNode for Download {
    const NODE_NAME: &'static str = "download";
}

impl KdlRead for Download {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument("url");
        let path = read_download_path(reader, &url);
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `download` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });
        let size = reader.unsigned_property("size");
        let modrinth = ModrinthOrigin::read_with(reader);

        Self {
            url,
            path,
            checksums,
            size,
            modrinth,
        }
    }
}

impl KdlWrite for Download {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        self.checksums.write(node);
        if let Some(size) = self.size {
            node.push(("size", i128::from(size)));
        }
        if let Some(modrinth) = &self.modrinth {
            modrinth.write(node);
        }
    }
}

pub(crate) fn read_download_path(reader: &mut Reader, url: &str) -> RelativePath {
    let path = reader
        .parsed_property("path")
        .or_else(|| file_name_in_url(url));

    if path.is_none() {
        reader.reject("`download` needs a `path` when its url has no file name".to_owned());
    }

    path.unwrap_or_default()
}

pub(crate) fn write_download_path(node: &mut KdlNode, url: &str, path: &RelativePath) {
    if file_name_in_url(url).as_ref() != Some(path) {
        node.push(("path", path.to_string()));
    }
}

fn file_name_in_url(url: &str) -> Option<RelativePath> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let escaped_name = path.rsplit('/').next().unwrap_or_default();
    let name = percent_decode_str(escaped_name).decode_utf8().ok()?;
    let name = RelativePath::parse(&name).ok()?;
    let is_file_name = !name.is_root() && name.without_parent() == name;

    is_file_name.then_some(name)
}
