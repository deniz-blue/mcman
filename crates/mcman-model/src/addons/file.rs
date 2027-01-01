use std::path::{Path, PathBuf};

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_property, EntryDescription, KdlRead, KdlVariant, KdlWrite, PathKind, Reader, ValueKind,
};
use url::Url;

use super::source_path;
use crate::satisfies::Satisfies;

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::File),
    "File path relative to the manifest",
);
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "Output file name").with_default("Same name");
const WEB_URL: EntryDescription = EntryDescription::new(
    "url",
    ValueKind::Url,
    "URL for modpacks to download the file from",
)
.with_default("File is included in the modpack");

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileAddon {
    pub from: PathBuf,
    pub path: RelativePath,
    pub url: Option<Url>,
}

impl KdlVariant for FileAddon {
    const TYPE_NAME: &'static str = "file";
    const MEANING: &'static str = "Use a local file";
}

impl KdlRead for FileAddon {
    fn read(reader: &mut Reader) -> Self {
        let from = source_path(reader.required_argument(&SOURCE));
        let path = reader
            .parsed_property(&PATH)
            .or_else(|| file_name_of(&from));

        if path.is_none() && !from.as_os_str().is_empty() {
            reader.reject("`file` needs a `path` when its source has no file name".to_owned());
        }

        Self {
            from,
            path: path.unwrap_or_default(),
            url: read_web_url(reader),
        }
    }
}

impl Satisfies for FileAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}

impl KdlWrite for FileAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
        if file_name_of(&self.from).as_ref() != Some(&self.path) {
            node.push((PATH.name, self.path.to_string()));
        }
        push_property(node, &WEB_URL, self.url.as_ref().map(Url::as_str));
    }
}

fn file_name_of(from: &Path) -> Option<RelativePath> {
    RelativePath::parse(from.file_name()?.to_str()?).ok()
}

fn read_web_url(reader: &mut Reader) -> Option<Url> {
    let text = reader.property(&WEB_URL)?;
    // unsup takes a packwiz metafile's url as absolute and never resolves it against the pack.
    let url = Url::parse(&text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"));

    if url.is_none() {
        reader.reject(format!(
            "`url` must be an absolute http or https URL, not `{text}`"
        ));
    }

    url
}
