use kdl::KdlNode;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::{
    EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind,
};
use percent_encoding::percent_decode_str;

use crate::package::source::{curseforge::CurseForgeOrigin, modrinth::ModrinthOrigin};

const URL: EntryDescription = EntryDescription::new("url", ValueKind::Url, "where the file is");
const SIZE: EntryDescription =
    EntryDescription::new("size", ValueKind::Number, "its size in bytes");
pub(crate) const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "Output file name")
        .with_default("File name from URL");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub size: Option<u64>,
    pub modrinth: Option<ModrinthOrigin>,
    pub curseforge: Option<CurseForgeOrigin>,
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
    const MEANING: &'static str = "a file to download";
}

impl KdlRead for Download {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument(&URL);
        let path = read_download_path(reader, &url);
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `download` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });
        let size = reader.unsigned_property(&SIZE);
        let modrinth = ModrinthOrigin::read_with(reader);
        let curseforge = CurseForgeOrigin::read_with(reader);

        Self {
            url,
            path,
            checksums,
            size,
            modrinth,
            curseforge,
        }
    }
}

impl KdlWrite for Download {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        self.checksums.write(node);
        if let Some(size) = self.size {
            node.push((SIZE.name, i128::from(size)));
        }
        if let Some(modrinth) = &self.modrinth {
            modrinth.write(node);
        }
        if let Some(curseforge) = &self.curseforge {
            curseforge.write(node);
        }
    }
}

pub(crate) fn read_download_path(reader: &mut Reader, url: &str) -> RelativePath {
    let path = reader
        .parsed_property(&PATH)
        .or_else(|| file_name_in_url(url));

    if path.is_none() {
        reader.reject("`download` needs a `path` when its url has no file name".to_owned());
    }

    path.unwrap_or_default()
}

pub(crate) fn write_download_path(node: &mut KdlNode, url: &str, path: &RelativePath) {
    if file_name_in_url(url).as_ref() != Some(path) {
        node.push((PATH.name, path.to_string()));
    }
}

pub(crate) fn file_name_in_url(url: &str) -> Option<RelativePath> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let escaped_name = path.rsplit('/').next().unwrap_or_default();
    let name = percent_decode_str(escaped_name).decode_utf8().ok()?;
    let name = RelativePath::parse(&name).ok()?;
    let is_file_name = !name.is_root() && name.without_parent() == name;

    is_file_name.then_some(name)
}
